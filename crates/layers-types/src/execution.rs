//! Execution boundary between Layers core and the Move VM adapter.
//!
//! Layers contracts are written in the Sui Move dialect (switch decided
//! 31 December 2026, Day 4; see `docs/SUI-SWITCH-INVESTIGATION.md`), so a
//! call names the objects it touches, not just scalar arguments: Sui Move
//! state lives in objects with identity, version and ownership. That is
//! why [`ExecutionRequest`] carries [`ObjectInput`]s alongside the
//! BCS-encoded arguments. The owned/shared distinction is modelled here,
//! in core, because it changes consensus ordering: an owned object can
//! only be touched by its owner, while a shared object can be touched by
//! anyone and so every call using one must be sequenced against the
//! others (see [`ObjectInput::requires_sequencing`]).
//!
//! The VM itself is not embedded yet. The planned route is a pinned git
//! revision of `move-vm-runtime` (Sui does not publish its Move VM crates
//! to crates.io) with Layers-owned state view, gas meter and natives, so
//! Layers keeps its own storage and fee design instead of inheriting
//! Sui's. Until the Day 9 proof — a coin transfer executing inside the
//! Rust node — nothing here executes Move code. These types stay
//! VM-agnostic in shape (plain ids, versions and digests, no Sui crate
//! types) so the adapter choice does not leak into consensus or the
//! transaction pool. Arguments are BCS-encoded bytes, opaque to core:
//! only the VM adapter knows the entry function's parameter types.
//!
//! Testnet prototype only (`layers-testnet-1`). Gas units here are an
//! abstract execution budget, not a fee in `tLAY`; the fee schedule is a
//! later design.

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
/// Maximum number of object inputs in one entry-function call.
///
/// Provisional testnet bound, set to match [`MAX_EXECUTION_ARGS`]: a real
/// call touches a handful of objects (a coin, a vault, the Clock), and
/// every input is a state lookup and, for shared objects, a contention
/// point consensus must sequence. 32 leaves ample headroom while bounding
/// the lock/lookup set an untrusted request can make the node assemble
/// before the VM runs. Revisit when programmable multi-call transactions
/// are designed; a single entry-function call should not need more.
pub const MAX_OBJECT_INPUTS: usize = 32;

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

/// Identity of one Move object: 32 bytes, the same width as an
/// [`Address`], because in Sui Move an object id and an address live in
/// the same space (an object's id is usable where an address is).
///
/// A distinct wrapper rather than a bare [`Address`] so an account
/// address cannot be passed where an object id is meant, or the reverse,
/// without an explicit conversion. The zero id is rejected: it names no
/// object (system objects get real ids at genesis), so accepting it
/// would only defer a guaranteed lookup failure to execution time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ObjectId([u8; 32]);

impl ObjectId {
    /// Build an object id, rejecting the all-zero id.
    pub fn new(bytes: [u8; 32]) -> Result<Self, Vec<String>> {
        if bytes == [0u8; 32] {
            Err(vec!["object id is the zero id".to_string()])
        } else {
            Ok(Self(bytes))
        }
    }

    /// The same 32 bytes viewed as an [`Address`], for the places Sui
    /// Move treats an object id as an address. The reverse conversion is
    /// [`Self::from_address`], which still rejects zero.
    pub fn to_address(&self) -> Address {
        Address::new(self.0)
    }

    /// View an address's bytes as an object id, rejecting the zero
    /// address for the same reason [`Self::new`] rejects the zero id.
    pub fn from_address(address: Address) -> Result<Self, Vec<String>> {
        Self::new(*address.as_bytes())
    }

    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// Lowercase `0x`-prefixed hex, 66 characters, like [`Address`].
    pub fn to_hex(&self) -> String {
        self.to_address().to_hex()
    }
}

impl fmt::Display for ObjectId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_hex())
    }
}

/// Parse `0x<64 hex digits>` (the `0x` is optional, as for [`Address`]),
/// rejecting the zero id. Errors are a problem list, like the other
/// constructors in this module.
impl FromStr for ObjectId {
    type Err = Vec<String>;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        let address = input
            .parse::<Address>()
            .map_err(|e| vec![format!("invalid object id: {e}")])?;
        Self::from_address(address)
    }
}

/// A reference to one exact version of one owned object: id, version and
/// content digest. This is what a sender pins when a call spends or reads
/// an object it owns; if the object has moved on since, the version and
/// digest no longer match state and the call must be rebuilt, not
/// executed against a different version than the sender saw.
///
/// Provisional version rule: versions start at 1 (as in Sui, where a
/// freshly created object is version 1 and each mutation increments it),
/// so version 0 is rejected. The digest is an opaque 32-byte content
/// hash supplied by state; core only checks it is non-zero, because an
/// all-zero digest is a placeholder that was never filled in, not a real
/// hash of anything. Which hash function produces it is the state/VM
/// adapter's design, not settled here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ObjectRef {
    id: ObjectId,
    version: u64,
    digest: [u8; 32],
}

impl ObjectRef {
    /// Build an object reference, collecting every problem found: zero
    /// version and zero digest. (The id is already validated by
    /// [`ObjectId`].)
    pub fn new(id: ObjectId, version: u64, digest: [u8; 32]) -> Result<Self, Vec<String>> {
        let mut problems = Vec::new();
        if version == 0 {
            problems.push(
                "object version is zero; versions start at 1".to_string(),
            );
        }
        if digest == [0u8; 32] {
            problems.push("object digest is all zero".to_string());
        }
        if problems.is_empty() {
            Ok(Self {
                id,
                version,
                digest,
            })
        } else {
            Err(problems)
        }
    }

    pub fn id(&self) -> ObjectId {
        self.id
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn digest(&self) -> &[u8; 32] {
        &self.digest
    }
}

/// A shared-object input: an object anyone may use, identified by id and
/// the version at which it became shared.
///
/// Unlike an owned object there is no pinned current version or digest:
/// other calls may have mutated the object since the sender built this
/// request, which is exactly why shared inputs must be sequenced by
/// consensus (see [`ObjectInput::requires_sequencing`]) and read at
/// execution time, not at submission time. `initial_shared_version`
/// records when sharing began so the adapter can tell a genuinely shared
/// object from an owned one being passed off as shared; it follows the
/// same provisional versions-start-at-1 rule as [`ObjectRef`].
/// `mutable` says whether the call needs write access; a read-only
/// shared input (`mutable: false`) can in principle run alongside other
/// readers, though Layers does not exploit that yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SharedObjectInput {
    id: ObjectId,
    initial_shared_version: u64,
    mutable: bool,
}

impl SharedObjectInput {
    /// Build a shared-object input, rejecting a zero
    /// `initial_shared_version` (versions start at 1).
    pub fn new(
        id: ObjectId,
        initial_shared_version: u64,
        mutable: bool,
    ) -> Result<Self, Vec<String>> {
        if initial_shared_version == 0 {
            Err(vec![
                "initial_shared_version is zero; versions start at 1".to_string(),
            ])
        } else {
            Ok(Self {
                id,
                initial_shared_version,
                mutable,
            })
        }
    }

    pub fn id(&self) -> ObjectId {
        self.id
    }

    pub fn initial_shared_version(&self) -> u64 {
        self.initial_shared_version
    }

    pub fn mutable(&self) -> bool {
        self.mutable
    }
}

/// One object a call touches, in the order the entry function declares
/// its object parameters.
///
/// The owned/shared split mirrors Sui Move's object model because the
/// two order differently, which consensus has to know before execution:
/// an owned object has a single owner, so only that owner's calls can
/// conflict over it and the pinned [`ObjectRef`] settles which version
/// is spent; a shared object is contended by everyone, so calls using
/// one must be sequenced relative to each other. Provisional and
/// deliberately small: no immutable/frozen-object variant and no
/// receiving-object variant until a framework module needs one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ObjectInput {
    /// An owned object, pinned to an exact version and digest.
    Owned(ObjectRef),
    /// A shared object, read at its current version at execution time.
    Shared(SharedObjectInput),
}

impl ObjectInput {
    /// An owned-object input pinned to `reference`'s exact version.
    pub fn owned(reference: ObjectRef) -> Self {
        Self::Owned(reference)
    }

    /// A shared-object input; see [`SharedObjectInput::new`] for the
    /// version rule.
    pub fn shared(
        id: ObjectId,
        initial_shared_version: u64,
        mutable: bool,
    ) -> Result<Self, Vec<String>> {
        Ok(Self::Shared(SharedObjectInput::new(
            id,
            initial_shared_version,
            mutable,
        )?))
    }

    pub fn object_id(&self) -> ObjectId {
        match self {
            Self::Owned(reference) => reference.id(),
            Self::Shared(shared) => shared.id(),
        }
    }

    pub fn is_owned(&self) -> bool {
        matches!(self, Self::Owned(_))
    }

    pub fn is_shared(&self) -> bool {
        matches!(self, Self::Shared(_))
    }

    /// Whether consensus must sequence this call against other calls
    /// touching the same object. True for shared inputs: anyone may use
    /// the object, so the order calls execute in is observable and must
    /// be agreed. False for owned inputs: the pinned version already
    /// fixes what is spent, and only the owner can spend it. This is a
    /// statement about ordering requirements, not a claim that Layers
    /// consensus implements a fast path for owned-only calls yet.
    pub fn requires_sequencing(&self) -> bool {
        self.is_shared()
    }

    /// Write access requested, for shared inputs. `None` for owned
    /// inputs: whether an owned object is taken by value or by immutable
    /// reference is fixed by the entry function's signature, not chosen
    /// by the sender, so there is no flag to carry.
    pub fn mutable(&self) -> Option<bool> {
        match self {
            Self::Owned(_) => None,
            Self::Shared(shared) => Some(shared.mutable()),
        }
    }
}

/// One entry-function call handed to the Move VM adapter.
///
/// `args` are BCS-encoded argument bytes in declaration order, opaque to
/// core. `object_inputs` are the objects the call touches, also in
/// declaration order; they are separate from `args` because core must
/// inspect them (ownership, sequencing, duplicate ids) before execution,
/// while argument bytes stay opaque. `max_gas_units` is the sender's
/// execution budget: the adapter must stop at or before it, and
/// [`ExecutionOutcome`] enforces that the reported usage never exceeds
/// it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecutionRequest {
    sender: Address,
    entry: EntryFunctionId,
    args: Vec<Vec<u8>>,
    object_inputs: Vec<ObjectInput>,
    max_gas_units: u64,
}

impl ExecutionRequest {
    /// Build a request with no object inputs, collecting every problem
    /// found: zero sender, zero gas budget, and argument count/size over
    /// the provisional testnet limits above. Calls that touch objects
    /// use [`Self::new_with_object_inputs`].
    pub fn new(
        sender: Address,
        entry: EntryFunctionId,
        args: Vec<Vec<u8>>,
        max_gas_units: u64,
    ) -> Result<Self, Vec<String>> {
        Self::new_with_object_inputs(sender, entry, args, Vec::new(), max_gas_units)
    }

    /// Build a request carrying `object_inputs`, collecting every
    /// problem found: everything [`Self::new`] checks, plus more than
    /// [`MAX_OBJECT_INPUTS`] object inputs and the same object id listed
    /// twice. A duplicate id is rejected whatever the mix of owned and
    /// shared: one call naming one object in two parameter slots would
    /// make ownership and sequencing ambiguous, and no entry function
    /// needs it — a function that wants the same object twice is a
    /// design smell to fix in Move, not accommodate here.
    pub fn new_with_object_inputs(
        sender: Address,
        entry: EntryFunctionId,
        args: Vec<Vec<u8>>,
        object_inputs: Vec<ObjectInput>,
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
        if object_inputs.len() > MAX_OBJECT_INPUTS {
            problems.push(format!(
                "{} object inputs, over the {MAX_OBJECT_INPUTS}-object-input limit",
                object_inputs.len()
            ));
        }
        for (i, input) in object_inputs.iter().enumerate() {
            if object_inputs[..i]
                .iter()
                .any(|earlier| earlier.object_id() == input.object_id())
            {
                problems.push(format!(
                    "object input {i} duplicates an earlier object input id {}",
                    input.object_id()
                ));
            }
        }
        if problems.is_empty() {
            Ok(Self {
                sender,
                entry,
                args,
                object_inputs,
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

    /// Objects the call touches, in declaration order. Empty for a call
    /// built with [`Self::new`].
    pub fn object_inputs(&self) -> &[ObjectInput] {
        &self.object_inputs
    }

    /// Whether any object input is shared, and so whether consensus must
    /// sequence this call against other calls touching that object (see
    /// [`ObjectInput::requires_sequencing`]).
    pub fn requires_sequencing(&self) -> bool {
        self.object_inputs
            .iter()
            .any(ObjectInput::requires_sequencing)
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

    fn object_id(byte: u8) -> ObjectId {
        ObjectId::new([byte; 32]).unwrap()
    }

    fn owned_input(byte: u8) -> ObjectInput {
        ObjectInput::owned(
            ObjectRef::new(object_id(byte), 1, [0xaa; 32]).unwrap(),
        )
    }

    #[test]
    fn object_id_rejects_zero_and_round_trips_through_hex() {
        assert_eq!(ObjectId::new([0u8; 32]).unwrap_err().len(), 1);
        assert!(ObjectId::from_address(Address::ZERO).is_err());
        assert!(format!("0x{}", "00".repeat(32))
            .parse::<ObjectId>()
            .is_err());

        let id = object_id(0xab);
        assert_eq!(id.to_hex(), format!("0x{}", "ab".repeat(32)));
        assert_eq!(format!("{id}"), id.to_hex());
        assert_eq!(id.to_hex().parse::<ObjectId>().unwrap(), id);
        // Bare hex and uppercase parse like Address does.
        assert_eq!("AB".repeat(32).parse::<ObjectId>().unwrap(), id);
        assert_eq!(id.to_address(), addr(0xab));
        assert_eq!(ObjectId::from_address(addr(0xab)).unwrap(), id);
        assert_eq!(id.as_bytes(), &[0xab; 32]);

        for bad in ["0x1234", "not-hex"] {
            assert!(bad.parse::<ObjectId>().is_err(), "{bad}");
        }
    }

    #[test]
    fn object_ref_rejects_zero_version_and_zero_digest_together() {
        let ok = ObjectRef::new(object_id(3), 1, [0x11; 32]).unwrap();
        assert_eq!(ok.id(), object_id(3));
        assert_eq!(ok.version(), 1);
        assert_eq!(ok.digest(), &[0x11; 32]);

        assert_eq!(
            ObjectRef::new(object_id(3), 0, [0x11; 32])
                .unwrap_err()
                .len(),
            1
        );
        assert_eq!(
            ObjectRef::new(object_id(3), 2, [0u8; 32])
                .unwrap_err()
                .len(),
            1
        );
        // Both problems are collected, not just the first.
        let problems = ObjectRef::new(object_id(3), 0, [0u8; 32]).unwrap_err();
        assert_eq!(problems.len(), 2, "{problems:?}");
    }

    #[test]
    fn shared_object_input_rejects_zero_initial_shared_version() {
        let shared = SharedObjectInput::new(object_id(4), 7, true).unwrap();
        assert_eq!(shared.id(), object_id(4));
        assert_eq!(shared.initial_shared_version(), 7);
        assert!(shared.mutable());

        assert!(SharedObjectInput::new(object_id(4), 0, false).is_err());
        assert!(ObjectInput::shared(object_id(4), 0, true).is_err());
    }

    #[test]
    fn object_input_distinguishes_owned_from_shared() {
        let owned = owned_input(5);
        assert!(owned.is_owned());
        assert!(!owned.is_shared());
        assert!(!owned.requires_sequencing());
        assert_eq!(owned.mutable(), None);
        assert_eq!(owned.object_id(), object_id(5));

        let shared_mutable = ObjectInput::shared(object_id(6), 3, true).unwrap();
        assert!(shared_mutable.is_shared());
        assert!(!shared_mutable.is_owned());
        assert!(shared_mutable.requires_sequencing());
        assert_eq!(shared_mutable.mutable(), Some(true));
        assert_eq!(shared_mutable.object_id(), object_id(6));

        let shared_read_only = ObjectInput::shared(object_id(7), 3, false).unwrap();
        assert!(shared_read_only.requires_sequencing());
        assert_eq!(shared_read_only.mutable(), Some(false));
    }

    #[test]
    fn execution_request_without_object_inputs_stays_compatible() {
        let request =
            ExecutionRequest::new(addr(2), entry(), vec![vec![1]], 1_000).unwrap();
        assert!(request.object_inputs().is_empty());
        assert!(!request.requires_sequencing());
    }

    #[test]
    fn execution_request_carries_owned_and_shared_object_inputs() {
        let shared = ObjectInput::shared(object_id(9), 2, true).unwrap();
        let request = ExecutionRequest::new_with_object_inputs(
            addr(2),
            entry(),
            Vec::new(),
            vec![owned_input(8), shared],
            1_000,
        )
        .unwrap();
        assert_eq!(request.object_inputs().len(), 2);
        assert_eq!(request.object_inputs()[0].object_id(), object_id(8));
        assert_eq!(request.object_inputs()[1], shared);
        // One shared input is enough to require sequencing.
        assert!(request.requires_sequencing());

        let owned_only = ExecutionRequest::new_with_object_inputs(
            addr(2),
            entry(),
            Vec::new(),
            vec![owned_input(8)],
            1_000,
        )
        .unwrap();
        assert!(!owned_only.requires_sequencing());

        // Exactly at the object-input limit is accepted.
        let at_limit = ExecutionRequest::new_with_object_inputs(
            addr(2),
            entry(),
            Vec::new(),
            (1..=MAX_OBJECT_INPUTS as u8).map(owned_input).collect(),
            1,
        )
        .unwrap();
        assert_eq!(at_limit.object_inputs().len(), MAX_OBJECT_INPUTS);
    }

    #[test]
    fn execution_request_rejects_too_many_and_duplicate_object_inputs() {
        let too_many: Vec<ObjectInput> =
            (1..=(MAX_OBJECT_INPUTS as u8 + 1)).map(owned_input).collect();
        assert!(ExecutionRequest::new_with_object_inputs(
            addr(2),
            entry(),
            Vec::new(),
            too_many,
            1_000,
        )
        .is_err());

        // Same id twice as owned inputs.
        assert!(ExecutionRequest::new_with_object_inputs(
            addr(2),
            entry(),
            Vec::new(),
            vec![owned_input(8), owned_input(8)],
            1_000,
        )
        .is_err());

        // Same id once owned and once shared is still a duplicate.
        let shared_same = ObjectInput::shared(object_id(8), 1, true).unwrap();
        let problems = ExecutionRequest::new_with_object_inputs(
            addr(2),
            entry(),
            Vec::new(),
            vec![owned_input(8), shared_same],
            1_000,
        )
        .unwrap_err();
        assert_eq!(problems.len(), 1, "{problems:?}");

        // A third copy is reported as its own problem.
        let problems = ExecutionRequest::new_with_object_inputs(
            addr(2),
            entry(),
            Vec::new(),
            vec![owned_input(8), owned_input(8), owned_input(8)],
            1_000,
        )
        .unwrap_err();
        assert_eq!(problems.len(), 2, "{problems:?}");

        // Object-input problems collect alongside the existing checks.
        let problems = ExecutionRequest::new_with_object_inputs(
            Address::ZERO,
            entry(),
            Vec::new(),
            vec![owned_input(8), owned_input(8)],
            0,
        )
        .unwrap_err();
        assert_eq!(problems.len(), 3, "{problems:?}");
    }
}
