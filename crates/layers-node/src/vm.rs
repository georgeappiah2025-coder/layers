//! Move VM integration status for Layers Day 4 (Sui switch day).
//!
//! Testnet prototype only: network `layers-testnet-1`, native testnet coin
//! `tLAY` (8 decimals, no value). No mainnet, no real funds, no token sale,
//! and no claim of audit.
//!
//! Day 4 switches the Move dialect from Aptos to Sui (decision approved
//! 2026-12-31; see `docs/SUI-SWITCH-INVESTIGATION.md`). The chosen backend
//! is Sui Move via the low-level `move-vm-runtime` crate from
//! `external-crates/move` in the Sui monorepo, embedded at a pinned git
//! revision with Layers-owned state view, gas meter, natives, transaction
//! context and genesis publishing. That stack is Apache-2.0, which is the
//! reason for the switch; the licence inventory of the exact pinned
//! revision is recorded on Day 9, when the pin is chosen.
//!
//! Nothing here executes Move yet. `execution_enabled` is `false`, the
//! backend is not embedded, and validation refuses any configuration that
//! claims execution is on before the backend actually is. The switch is
//! only proven when a coin transfer executes inside this Rust node, which
//! is the Day 9 milestone; see `node/VM-INTEGRATION.md`.

/// How the node intends to obtain its Move VM, and whether it has it yet.
///
/// Every field is a compile-time constant for now because there is exactly
/// one honest configuration today: Sui Move chosen, not yet embedded,
/// execution off. Making these runtime-configurable before Day 9 would
/// only create ways to claim execution exists when it does not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VmConfig {
    /// Chosen Move VM backend.
    pub backend: &'static str,
    /// How the backend will be integrated.
    pub integration_mode: &'static str,
    /// Move dialect the framework modules target.
    pub dialect: &'static str,
    /// Placeholder for the published Layers package address. Sui Move
    /// packages are published under an address assigned at genesis /
    /// publish time, so `0x0` is a placeholder, not a real address; it is
    /// replaced by the assigned package address when genesis publishes
    /// the framework. There is no fixed framework address to hard-code.
    pub framework_address: &'static str,
    /// Licence of the chosen VM stack, with the inventory caveat.
    pub licence: &'static str,
    /// Whether the backend crate is actually linked into this binary.
    pub backend_embedded: bool,
    /// Whether transactions may execute Move code. Must stay `false`
    /// until `backend_embedded` is true and execution is tested.
    pub execution_enabled: bool,
    /// Roadmap milestone at which execution is first expected.
    pub execution_milestone: &'static str,
}

impl VmConfig {
    /// The current decision (Day 4): Sui Move chosen, not yet embedded.
    ///
    /// Renamed from the Day 3 `provisional()` because the dialect choice
    /// is no longer provisional: Sui Move was approved on 2026-12-31 and
    /// Day 4 rewrites the framework modules in that dialect. What is
    /// still pending is the embedding, not the decision.
    pub const fn current_decision() -> Self {
        Self {
            backend: "sui-move (move-vm-runtime)",
            integration_mode: "pinned git revision, not yet embedded",
            dialect: "sui move (object model)",
            // Placeholder only: the real package address is assigned at
            // genesis/publish. See the field documentation above.
            framework_address: "0x0",
            licence: "Apache-2.0 (pinned revision inventory pending Day 9)",
            backend_embedded: false,
            execution_enabled: false,
            execution_milestone:
                "Day 9: coin transfer executes in the Rust node",
        }
    }

    /// Every problem with this configuration, empty if it is coherent.
    ///
    /// The load-bearing rule: execution cannot be enabled while the
    /// backend is not embedded. The node must never report, or act as
    /// if, Move execution exists before it does.
    pub fn validate(&self) -> Vec<String> {
        let mut problems = Vec::new();
        if self.backend.is_empty() {
            problems.push("backend must not be empty".to_string());
        }
        if self.integration_mode.is_empty() {
            problems.push("integration_mode must not be empty".to_string());
        }
        if self.dialect.is_empty() {
            problems.push("dialect must not be empty".to_string());
        }
        if !self.framework_address.starts_with("0x") || self.framework_address.len() <= 2 {
            problems.push(format!(
                "framework_address must be a 0x-prefixed address, got {:?}",
                self.framework_address
            ));
        }
        if self.licence.is_empty() {
            problems.push("licence must not be empty".to_string());
        }
        if self.execution_enabled && !self.backend_embedded {
            problems.push(
                "execution_enabled cannot be true while the Move VM backend \
                 is not embedded"
                    .to_string(),
            );
        }
        problems
    }

    /// This configuration as JSON, hand-rolled like the genesis template
    /// in `main.rs` so the node gains no new dependency for one report.
    pub fn to_json(&self) -> String {
        format!(
            "{{\n  \"network\": \"layers-testnet-1\",\n  \"vm\": {{\n    \"backend\": {},\n    \"integration_mode\": {},\n    \"dialect\": {},\n    \"framework_address\": {},\n    \"licence\": {},\n    \"backend_embedded\": {},\n    \"execution_enabled\": {},\n    \"execution_milestone\": {}\n  }},\n  \"warning\": \"Testnet prototype only. No Move code executes in this node yet. No mainnet, no real funds, not audited.\"\n}}\n",
            json_string(self.backend),
            json_string(self.integration_mode),
            json_string(self.dialect),
            json_string(self.framework_address),
            json_string(self.licence),
            self.backend_embedded,
            self.execution_enabled,
            json_string(self.execution_milestone),
        )
    }
}

/// The VM status this node reports: the current decision, validated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VmStatus {
    pub config: VmConfig,
}

impl VmStatus {
    /// Current status. Panics only if the compile-time configuration were
    /// incoherent, which the unit tests below rule out.
    pub fn current() -> Self {
        let config = VmConfig::current_decision();
        debug_assert!(config.validate().is_empty());
        Self { config }
    }

    pub fn to_json(&self) -> String {
        self.config.to_json()
    }
}

/// Quote and escape a string as a JSON string literal.
fn json_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ch if (ch as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", ch as u32)),
            ch => out.push(ch),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_decision_records_day4_sui_switch_honestly() {
        let config = VmConfig::current_decision();
        assert_eq!(config.backend, "sui-move (move-vm-runtime)");
        assert_eq!(
            config.integration_mode,
            "pinned git revision, not yet embedded"
        );
        assert_eq!(config.dialect, "sui move (object model)");
        // 0x0 is a placeholder: the package address is assigned at
        // genesis/publish, there is no fixed framework address.
        assert_eq!(config.framework_address, "0x0");
        assert_eq!(
            config.licence,
            "Apache-2.0 (pinned revision inventory pending Day 9)"
        );
        assert!(!config.backend_embedded);
        assert!(!config.execution_enabled);
        assert!(config.execution_milestone.starts_with("Day 9"));
        assert!(
            config.execution_milestone.contains("coin transfer"),
            "{}",
            config.execution_milestone
        );
        assert!(config.validate().is_empty(), "{:?}", config.validate());
    }

    #[test]
    fn execution_cannot_be_enabled_before_backend_is_embedded() {
        let mut config = VmConfig::current_decision();
        config.execution_enabled = true;
        let problems = config.validate();
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("not embedded"), "{problems:?}");

        // The same flag is coherent once the backend really is embedded;
        // Day 9 flips both together, after execution tests exist.
        config.backend_embedded = true;
        assert!(config.validate().is_empty(), "{:?}", config.validate());
    }

    #[test]
    fn malformed_framework_address_is_rejected() {
        let mut config = VmConfig::current_decision();
        config.framework_address = "1";
        assert!(!config.validate().is_empty());
        config.framework_address = "0x";
        assert!(!config.validate().is_empty());
        // The 0x0 placeholder is well-formed and must validate.
        config.framework_address = "0x0";
        assert!(config.validate().is_empty(), "{:?}", config.validate());
    }

    #[test]
    fn empty_licence_is_rejected() {
        let mut config = VmConfig::current_decision();
        config.licence = "";
        assert!(!config.validate().is_empty());
    }

    #[test]
    fn json_reports_sui_backend_and_execution_off() {
        let json = VmStatus::current().to_json();
        assert!(json.contains("\"network\": \"layers-testnet-1\""), "{json}");
        assert!(
            json.contains("\"backend\": \"sui-move (move-vm-runtime)\""),
            "{json}"
        );
        assert!(
            json.contains(
                "\"integration_mode\": \"pinned git revision, not yet embedded\""
            ),
            "{json}"
        );
        assert!(
            json.contains("\"dialect\": \"sui move (object model)\""),
            "{json}"
        );
        assert!(json.contains("\"framework_address\": \"0x0\""), "{json}");
        assert!(
            json.contains(
                "\"licence\": \"Apache-2.0 (pinned revision inventory pending Day 9)\""
            ),
            "{json}"
        );
        assert!(json.contains("\"backend_embedded\": false"), "{json}");
        assert!(json.contains("\"execution_enabled\": false"), "{json}");
        assert!(json.contains("Day 9"), "{json}");
        // No secret-shaped fields in a status report, ever.
        let lower = json.to_lowercase();
        assert!(!lower.contains("private_key"), "{json}");
        assert!(!lower.contains("mnemonic"), "{json}");
    }

    #[test]
    fn json_string_escapes_quotes_backslashes_and_controls() {
        assert_eq!(json_string("plain"), "\"plain\"");
        assert_eq!(json_string("a\"b\\c\nd"), "\"a\\\"b\\\\c\\nd\"");
        assert_eq!(json_string("\u{1}"), "\"\\u0001\"");
    }
}
