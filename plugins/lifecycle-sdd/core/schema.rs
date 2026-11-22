use kernel_ir::idl::lifecycle::LifecycleSchema;
use serde_json::Value;

pub fn merge_sdd_5_schema(_cfg: &Value) -> Result<LifecycleSchema, String> {
    todo!("merge sdd-5 LifecycleSchema with monotonic phase_overrides")
}

pub fn default_sdd_5_schema() -> LifecycleSchema {
    todo!("construct canonical sdd-5 P0..P4 LifecycleSchema")
}
