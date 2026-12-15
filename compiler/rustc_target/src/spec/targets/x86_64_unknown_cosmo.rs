use crate::spec::{Arch, Target, TargetMetadata, base};

pub(crate) fn target() -> Target {
    let mut base = base::cosmo::opts();
    base.cpu = "x86-64".into();
    base.plt_by_default = false;
    // Cosmopolitan passes `-mno-red-zone` because Windows and certain signal/OS
    // paths do not preserve the System V x86-64 red zone below `%rsp`.
    base.disable_redzone = true;
    base.max_atomic_width = Some(64);
    base.linker = Some("x86_64-unknown-cosmo-cc".into());

    Target {
        llvm_target: "x86_64-unknown-cosmo".into(),
        metadata: TargetMetadata {
            description: Some("64-bit Cosmopolitan Libc (APE)".into()),
            tier: Some(3),
            host_tools: Some(false),
            std: Some(false),
        },
        pointer_width: 64,
        data_layout:
            "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128".into(),
        arch: Arch::X86_64,
        options: base,
    }
}
