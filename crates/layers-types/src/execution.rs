//! Execution boundary between Layers core and the Move VM adapter.
//!
//! Day 3 spike finding: neither Aptos nor Sui publishes its Move VM crates
//! to crates.io, so embedding the VM means a pinned git dependency (the
//! decision itself is recorded by the Move lane). Whatever adapter is
//! chosen, core hands it an [`ExecutionRequest`] and receives an
//! [`ExecutionOutcome`]; these types are deliberately VM-agnostic, so the
//! choice of VM does not leak into consensus or the transaction pool.
//! Arguments are BCS-encoded bytes, opaque to core: only the VM adapter
//! knows the entry function's parameter types.
//!
//! Testnet prototype only. Gas units here are an abstract execution
//! budget, not a fee in `tLAY`; the fee schedule is a later design.

use std::fmt;
use std::str::FromStr;

use crate::Address;

/// Maximum length of a Move module or function identifier.
///
/// Provisional testnet bound: generous for any real identifier, small
/// enough to reject garbage before it reaches the VM.
pub const MAX_IDENTIFIER_LEN: usize = 128;
/// Maximum number of arguments in one entry-function call.
///
/// Entry functions take a handful of arguments in practice; 32 leaves
/// ample headroom while bounding what an untrusted request can make the
/// node allocate and forward.
pub const MAX_EXECUTION_ARGS: usize = 32;
/// Maximum size of one BCS-encoded argument, in bytes (64 KiB).
///
/// A BCS scalar is a few bytes and even a large `vector<u8>` argument
/// fits comfortably; anything bigger belongs in state, not in a call.
pub const MAX_EXECUTION_ARG_BYTES: usize = 64 * 1024;
/// Maximum combined size of all arguments in one call, in bytes (256 KiB).
pub const MAX_EXECUTION_ARGS_TOTAL_BYTES: usize = 256 * 1024;

/// Collect every problem with a Move identifier (`kind` names it in
/// messages, e.g. `"module"`).
///
/// A Move identifier is non-empty, starts with a letter or underscore,
/// and continues with letters, digits or underscores.
fn validate_identifier(kind: &str, identifier: &str) -> Vec<String> {
    let mut problems = Vec::new();
    if identifier.is_empty() {
        problems.push(format!("{kind} identifier is empty"));
        return problems;
    }
    if identifier.len() > MAX_IDENTIFIER_LEN {
        problems.push(format!(
            "{kind} identifier is {} bytes, over the {MAX_IDENTIFIER_LEN}-byte limit",
            identifier.len()
        ));
    }
    let mut chars = identifier.chars();
    let first = chars.next().expect("non-empty checked above");
    if !(first.is_ascii_alphabetic() || first == '_') {
        problems.push(format!(
            "{kind} identifier {identifier:?} must start with a letter or underscore"
        ));
    }
    if let Some(bad) = chars.find(|c| !(c.is_ascii_alphanumeric() || *c == '_')) {
        problems.push(format!(
            "{kind} identifier {identifier:?} contains invalid character {bad:?}"
        ));
    }
    problems
}

/// Identifies a Move entry function: `0x<address>::<module>::<function>`.
///
/// Construction validates both identifiers and rejects the zero address,
/// so an `EntryFunctionId` value always names a callable-shaped target.
/// It does not check that the module or function exists; that is the VM
/// adapter's job at execution time.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct EntryFunctionId {
    address: Address,
    module: String,
    function: String,
}

impl EntryFunctionId {
    /// Build an entry function id, collecting every problem found.
    pub fn new(
        address: Address,
        module: impl Into<String>,
        function: impl Into<String>,
    ) -> Result<Self, Vec<String>> {
        let module = module.into();
        let function = function.into();
        let mut problems = Vec::new();
        if address.is_zero() {
            problems.push("entry function address is the zero address".to_string());
        }
        problems.extend(validate_identifier("module", &module));
        problems.extend(validate_identifier("function", &function));
        if problems.is_empty() {
            Ok(Self {
                address,
                module,
                function,
            })
        } else {
            Err(problems)
        }
    }

    pub fn address(&self) -> Address {
        self.address
    }

    pub fn module(&self) -> &str {
        &self.module
    }

    pub fn function(&self) -> &str {
        &self.function
    }
}

impl fmt::Display for EntryFunctionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}::{}::{}", self.address, self.module, self.function)
    }
}

/// Parse `0x<64 hex digits>::<module>::<function>`, the [`fmt::Display`]
/// form. Errors are the same problem list [`EntryFunctionId::new`]
/// returns, plus address parse failures.
impl FromStr for EntryFunctionId {
    type Err = Vec<String>;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        let mut parts = input.split("::");
        let (Some(address), Some(module), Some(function), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(vec![format!(
                "entry function id {input:?} is not of the form \
                 0x<address>::<module>::<function>"
            )]);
        };
        let address = address
            .parse::<Address>()
            .map_err(|e| vec![format!("invalid entry function address: {e}")])?;
        Self::new(address, module, function)
    }
}

/// One entry-function call handed to the Move VM adapter.
///
/// `args` are BCS-encoded argument bytes in declaration order, opaque to
/// core. `max_gas_units` is the sender's execution budget: the adapter
/// must stop at or before it, and [`ExecutionOutcome`] enforces that the
/// reported usage never exceeds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecutionRequest {
    sender: Address,
    entry: EntryFunctionId,
    args: Vec<Vec<u8>>,
    max_gas_units: u64,
}

impl ExecutionRequest {
    /// Build a request, collecting every problem found: zero sender,
    /// zero gas budget, and argument count/size over the provisional
    /// testnet limits above.
    pub fn new(
        sender: Address,
        entry: EntryFunctionId,
        args: Vec<Vec<u8>>,
        max_gas_units: u64,
    ) -> Result<Self, Vec<String>> {
        let mut problems = Vec::new();
        if sender.is_zero() {
            problems.push("sender is the zero address".to_string());
        }
        if max_gas_units == 0 {
            problems.push("max_gas_units is zero".to_string());
        }
        if args.len() > MAX_EXECUTION_ARGS {
            problems.push(format!(
                "{} arguments, over the {MAX_EXECUTION_ARGS}-argument limit",
                args.len()
            ));
        }
        let mut total_bytes = 0usize;
        for (i, arg) in args.iter().enumerate() {
            if arg.len() > MAX_EXECUTION_ARG_BYTES {
                problems.push(format!(
                    "argument {i} is {} bytes, over the \
                     {MAX_EXECUTION_ARG_BYTES}-byte limit",
                    arg.len()
                ));
            }
            total_bytes = total_bytes.saturating_add(arg.len());
        }
        if total_bytes > MAX_EXECUTION_ARGS_TOTAL_BYTES {
            problems.push(format!(
                "arguments total {total_bytes} bytes, over the \
                 {MAX_EXECUTION_ARGS_TOTAL_BYTES}-byte limit"
            ));
        }
        if problems.is_empty() {
            Ok(Self {
                sender,
                entry,
                args,
                max_gas_units,
            })
        } else {
            Err(problems)
        }
    }

    pub fn sender(&self) -> Address {
        self.sender
    }

    pub fn entry(&self) -> &EntryFunctionId {
        &self.entry
    }

    /// BCS-encoded arguments, in declaration order.
    pub fn args(&self) -> &[Vec<u8>] {
        &self.args
    }

    pub fn max_gas_units(&self) -> u64 {
        self.max_gas_units
    }
}

/// The result of executing an [`ExecutionRequest`], as reported by the
/// Move VM adapter.
///
/// Fields are private and construction goes through [`Self::new`] (or
/// [`Self::success`] / [`Self::failure`]) so two invariants always hold:
/// `gas_used` never exceeds the request's `max_gas_units`, and an abort
/// code is present only on failure. A failure may still have no abort
/// code (out of gas, VM error); only a Move `abort` produces one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExecutionOutcome {
    success: bool,
    gas_used: u64,
    abort_code: Option<u64>,
}

impl ExecutionOutcome {
    /// Build an outcome for a request with budget `max_gas_units`,
    /// collecting every invariant violation found.
    pub fn new(
        success: bool,
        gas_used: u64,
        abort_code: Option<u64>,
        max_gas_units: u64,
    ) -> Result<Self, Vec<String>> {
        let mut problems = Vec::new();
        if gas_used > max_gas_units {
            problems.push(format!(
                "gas_used {gas_used} exceeds max_gas_units {max_gas_units}"
            ));
        }
        if success && abort_code.is_some() {
            problems.push("successful execution cannot carry an abort code".to_string());
        }
        if problems.is_empty() {
            Ok(Self {
                success,
                gas_used,
                abort_code,
            })
        } else {
            Err(problems)
        }
    }

    /// A successful execution that used `gas_used` of `max_gas_units`.
    pub fn success(gas_used: u64, max_gas_units: u64) -> Result<Self, Vec<String>> {
        Self::new(true, gas_used, None, max_gas_units)
    }

    /// A failed execution. `abort_code` is `Some` only when the Move
    /// code aborted with that code.
    pub fn failure(
        gas_used: u64,
        abort_code: Option<u64>,
        max_gas_units: u64,
    ) -> Result<Self, Vec<String>> {
        Self::new(false, gas_used, abort_code, max_gas_units)
    }

    pub fn is_success(&self) -> bool {
        self.success
    }

    pub fn gas_used(&self) -> u64 {
        self.gas_used
    }

    pub fn abort_code(&self) -> Option<u64> {
        self.abort_code
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn addr(byte: u8) -> Address {
        Address::new([byte; 32])
    }

    fn entry() -> EntryFunctionId {
        EntryFunctionId::new(addr(0x01), "coin", "transfer").unwrap()
    }

    #[test]
    fn entry_function_id_accepts_valid_identifiers() {
        for (module, function) in [
            ("coin", "transfer"),
            ("_agent_account", "spend_2"),
            ("A", "_"),
            ("a1_B2", "C3"),
        ] {
            let id = EntryFunctionId::new(addr(1), module, function).unwrap();
            assert_eq!(id.module(), module);
            assert_eq!(id.function(), function);
            assert_eq!(id.address(), addr(1));
        }
        let longest = "a".repeat(MAX_IDENTIFIER_LEN);
        assert!(EntryFunctionId::new(addr(1), longest, "f").is_ok());
    }

    #[test]
    fn entry_function_id_rejects_invalid_identifiers_and_zero_address() {
        for (module, function) in [
            ("", "transfer"),
            ("coin", ""),
            ("1coin", "transfer"),
            ("coin", "2transfer"),
            ("coin-module", "transfer"),
            ("coin", "transfer!"),
            ("coin.module", "transfer"),
            ("coin", "trans fer"),
            ("cöin", "transfer"),
        ] {
            assert!(
                EntryFunctionId::new(addr(1), module, function).is_err(),
                "{module}::{function} should be rejected"
            );
        }
        let too_long = "a".repeat(MAX_IDENTIFIER_LEN + 1);
        assert!(EntryFunctionId::new(addr(1), too_long, "f").is_err());
        assert!(EntryFunctionId::new(Address::ZERO, "coin", "transfer").is_err());

        // Every problem is collected, not just the first.
        let problems = EntryFunctionId::new(Address::ZERO, "", "9bad").unwrap_err();
        assert_eq!(problems.len(), 3, "{problems:?}");
    }

    #[test]
    fn entry_function_id_display_round_trips_through_parse() {
        let id = entry();
        let text = id.to_string();
        assert_eq!(
            text,
            format!("0x{}::coin::transfer", "01".repeat(32))
        );
        assert_eq!(text.parse::<EntryFunctionId>().unwrap(), id);

        for bad in [
            "coin::transfer",
            "0x01::coin",
            "0x01::coin::transfer::extra",
            "not-an-address::coin::transfer",
        ] {
            assert!(bad.parse::<EntryFunctionId>().is_err(), "{bad}");
        }
        // A well-formed string with an invalid identifier still fails.
        let bad_ident = format!("0x{}::1coin::transfer", "01".repeat(32));
        assert!(bad_ident.parse::<EntryFunctionId>().is_err());
    }

    #[test]
    fn execution_request_accepts_valid_call() {
        let request =
            ExecutionRequest::new(addr(2), entry(), vec![vec![1, 2, 3], Vec::new()], 1_000)
                .unwrap();
        assert_eq!(request.sender(), addr(2));
        assert_eq!(request.entry(), &entry());
        assert_eq!(request.args().len(), 2);
        assert_eq!(request.max_gas_units(), 1_000);

        // Exactly at each limit is accepted.
        let at_limits = ExecutionRequest::new(
            addr(2),
            entry(),
            vec![vec![0u8; MAX_EXECUTION_ARG_BYTES]; 4],
            1,
        )
        .unwrap();
        assert_eq!(at_limits.args().len(), 4);
        let max_args = ExecutionRequest::new(
            addr(2),
            entry(),
            vec![Vec::new(); MAX_EXECUTION_ARGS],
            1,
        )
        .unwrap();
        assert_eq!(max_args.args().len(), MAX_EXECUTION_ARGS);
    }

    #[test]
    fn execution_request_rejects_zero_sender_zero_gas_and_oversized_args() {
        assert!(
            ExecutionRequest::new(Address::ZERO, entry(), Vec::new(), 1_000).is_err()
        );
        assert!(ExecutionRequest::new(addr(2), entry(), Vec::new(), 0).is_err());
        assert!(ExecutionRequest::new(
            addr(2),
            entry(),
            vec![Vec::new(); MAX_EXECUTION_ARGS + 1],
            1_000,
        )
        .is_err());
        assert!(ExecutionRequest::new(
            addr(2),
            entry(),
            vec![vec![0u8; MAX_EXECUTION_ARG_BYTES + 1]],
            1_000,
        )
        .is_err());
        // Each argument is within its own limit but the total is not.
        assert!(ExecutionRequest::new(
            addr(2),
            entry(),
            vec![vec![0u8; MAX_EXECUTION_ARG_BYTES]; 5],
            1_000,
        )
        .is_err());

        let problems =
            ExecutionRequest::new(Address::ZERO, entry(), Vec::new(), 0).unwrap_err();
        assert_eq!(problems.len(), 2, "{problems:?}");
    }

    #[test]
    fn execution_outcome_enforces_gas_budget() {
        let ok = ExecutionOutcome::success(1_000, 1_000).unwrap();
        assert!(ok.is_success());
        assert_eq!(ok.gas_used(), 1_000);
        assert_eq!(ok.abort_code(), None);

        assert!(ExecutionOutcome::success(1_001, 1_000).is_err());
        assert!(ExecutionOutcome::failure(1_001, Some(7), 1_000).is_err());
        assert!(ExecutionOutcome::new(true, 5, None, 4).is_err());
    }

    #[test]
    fn execution_outcome_abort_code_only_on_failure() {
        let aborted = ExecutionOutcome::failure(500, Some(42), 1_000).unwrap();
        assert!(!aborted.is_success());
        assert_eq!(aborted.abort_code(), Some(42));

        // Failure without an abort code (out of gas, VM error) is fine.
        let no_code = ExecutionOutcome::failure(1_000, None, 1_000).unwrap();
        assert_eq!(no_code.abort_code(), None);

        assert!(ExecutionOutcome::new(true, 500, Some(42), 1_000).is_err());

        // Both violations are collected together.
        let problems = ExecutionOutcome::new(true, 2_000, Some(1), 1_000).unwrap_err();
        assert_eq!(problems.len(), 2, "{problems:?}");
    }
}
