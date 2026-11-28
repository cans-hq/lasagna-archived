//! Shared diagnostic rule taxonomy (P3 WO A1 task 4): the canonical rule
//! leaf names and message-code families the pipeline report planner and
//! the rule plugins stamp into diagnostics. Previously hardcoded as
//! scattered string literals inside `domains/pipeline/core/report_plan.rs`
//! (microkernel leak); now one additive ABI-level registry every consumer
//! derives from. `PhaseSpec.rules` (kernel-ir) carries the activated rule
//! ids — these constants are only the leaf selectors and stable message
//! codes the planner classifies by.

/// ARCH §3.1 baseline freeze gate leaf (`rule-topology/freeze-baseline`
/// in the default preset): the `PhaseSpec` rule whose id ends in this
/// leaf freezes the unit's baselined debt.
pub const BASELINE_FREEZE_RULE_LEAF: &str = "freeze-baseline";

/// ARCH §3.1 zero-baselined-debt gate leaf (`rule-topology/zero-baselined-debt`
/// in the default preset): the `PhaseSpec` rule whose id ends in this leaf
/// demands the unit carries no open baseline debt.
pub const BASELINE_DEBT_RULE_LEAF: &str = "zero-baselined-debt";

/// Stable message-code families that classify stub-law violations in
/// diagnostics (each code may carry an `_EXTENDED` suffix). Stamped by
/// the rule plugins into the message-code prefix; classified here so the
/// report planner never hand-rolls the literals.
pub const STUB_CODE_FAMILIES: &[&str] =
    &["STUB", "ZERO_STUBS", "MAX_STUBS", "IMPL_FORBIDDEN"];

/// Stable message-code family for zero-LOC file violations.
pub const ZERO_LOC_CODE_FAMILIES: &[&str] = &["ZERO_LOC"];
