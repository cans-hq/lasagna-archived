use kernel_ir::idl::lifecycle::{
    ApprovalPolicy, CiPhasePlan, LifecycleSchema, MountPolicy, PhaseId, PhaseSpec, QuarantineSpec,
};

pub fn default_sdd_5_schema() -> LifecycleSchema {
    let phases = vec![
        base_phase("P0", 0, &["P1"], ApprovalPolicy::Auto, MountPolicy::Forbidden, vec![0, 1, 2, 6]),
        base_phase("P1", 1, &["P2"], ApprovalPolicy::Signed, MountPolicy::Forbidden, vec![0, 1, 2, 3, 4, 6]),
        base_phase("P2", 2, &["P3"], ApprovalPolicy::Auto, MountPolicy::DevFlagged, vec![0, 1, 2, 3, 4, 5, 6]),
        base_phase("P3", 3, &["P4"], ApprovalPolicy::Auto, MountPolicy::Staging, vec![0, 1, 2, 3, 4, 5, 6]),
        base_phase("P4", 4, &[], ApprovalPolicy::Signed, MountPolicy::Production, vec![1, 2, 3, 4, 5, 6]),
    ];
    LifecycleSchema {
        plugin_id: "lifecycle-sdd".into(),
        initial_phase: PhaseId("P0".into()),
        phases,
    }
}

fn base_phase(
    id: &str,
    rank: u32,
    next: &[&str],
    approval: ApprovalPolicy,
    mount: MountPolicy,
    stages: Vec<u8>,
) -> PhaseSpec {
    PhaseSpec {
        id: PhaseId(id.into()),
        rank,
        allowed_next: next.iter().map(|s| PhaseId((*s).into())).collect(),
        approval,
        escalate_signed_if: vec![],
        write_rules: vec![],
        rules: vec![],
        lexical_bans: vec![],
        quarantine: QuarantineSpec {
            min_upstream_phase: if rank >= 3 { Some(PhaseId(id.into())) } else if rank >= 1 { Some(PhaseId("P1".into())) } else { None },
            allow_fake_fallback: rank <= 2,
        },
        ci_plan: CiPhasePlan {
            stages,
            test_globs: vec![],
            app_mount_policy: mount,
            strict: rank == 4,
        },
    }
}
