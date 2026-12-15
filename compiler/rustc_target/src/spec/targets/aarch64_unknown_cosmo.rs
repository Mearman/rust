use crate::spec::{Arch, Target, TargetMetadata, base};

pub(crate) fn target() -> Target {
    let mut base = base::cosmo::opts();
    base.max_atomic_width = Some(128);
    // Cosmopolitan uses x18 as its thread pointer and reserves x28 (`-ffixed-x18 -ffixed-x28`).
    base.features = "+v8a,+outline-atomics,+reserve-x18,+reserve-x28".into();
    base.linker = Some("aarch64-unknown-cosmo-cc".into());

    Target {
        llvm_target: "aarch64-unknown-cosmo".into(),
        metadata: TargetMetadata {
            description: Some("ARM64 Cosmopolitan Libc (APE)".into()),
            tier: Some(3),
            host_tools: Some(false),
            std: Some(false),
        },
        pointer_width: 64,
        data_layout: "e-m:e-p270:32:32-p271:32:32-p272:64:64-i8:8:32-i16:16:32-i64:64-i128:128-n32:64-S128-Fn32".into(),
        arch: Arch::AArch64,
        options: base,
    }
}
