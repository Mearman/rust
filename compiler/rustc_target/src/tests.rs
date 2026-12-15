use crate::json::ToJson;
use crate::spec::Target;

#[test]
fn report_unused_fields() {
    let json = r#"
    {
        "arch": "powerpc64",
        "data-layout": "e-m:e-i64:64-n32:64",
        "llvm-target": "powerpc64le-elf",
        "target-pointer-width": 64,
        "code-mode": "foo"
    }
    "#;
    let result = Target::from_json(json);
    eprintln!("{result:#?}");
    assert!(result.is_err());
}

#[test]
fn custom_arch_propagates_from_json() {
    let json = r#"
    {
        "llvm-target": "x86_64-unknown-none-gnu",
        "data-layout": "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128",
        "arch": "customarch",
        "target-endian": "little",
        "target-pointer-width": 64,
        "os": "customos",
        "linker-flavor": "ld.lld",
        "linker": "rust-lld",
        "executables": true
    }
    "#;
    rustc_span::create_session_if_not_set_then(rustc_span::edition::DEFAULT_EDITION, |_| {
        let (target, warnings) = Target::from_json(json).expect("json target parses");
        assert!(warnings.warning_messages().is_empty());
        assert_eq!(target.arch.desc(), "customarch");
        let serialized = target.to_json();
        assert_eq!(serialized["arch"], "customarch");
    });
}

#[test]
fn cosmo_targets_spec_properties() {
    use crate::spec::{Os, RelocModel, TargetTuple};

    let x86 = Target::expect_builtin(&TargetTuple::from_tuple("x86_64-unknown-cosmo"));
    assert_eq!(x86.os, Os::Cosmo);
    assert!(!x86.has_thread_local);
    assert_eq!(x86.relocation_model, RelocModel::Static);
    assert!(x86.disable_redzone);
    assert_eq!(x86.exe_suffix, ".com");

    let arm = Target::expect_builtin(&TargetTuple::from_tuple("aarch64-unknown-cosmo"));
    assert_eq!(arm.os, Os::Cosmo);
    assert!(!arm.has_thread_local);
    assert_eq!(arm.relocation_model, RelocModel::Static);
    assert_eq!(arm.exe_suffix, ".com");
    assert!(arm.features.contains("+reserve-x18"));
    assert!(arm.features.contains("+reserve-x28"));
}

#[test]
fn cosmo_aarch64_reserves_x18_and_x28() {
    use rustc_data_structures::fx::FxIndexSet;

    use crate::asm::{AArch64InlineAsmReg, InlineAsmArch};
    use crate::spec::TargetTuple;

    let arm = Target::expect_builtin(&TargetTuple::from_tuple("aarch64-unknown-cosmo"));
    let empty_features = FxIndexSet::default();

    assert!(
        AArch64InlineAsmReg::x18
            .validate(InlineAsmArch::AArch64, arm.relocation_model, &empty_features, &arm, false)
            .is_err()
    );
    assert!(
        AArch64InlineAsmReg::x28
            .validate(InlineAsmArch::AArch64, arm.relocation_model, &empty_features, &arm, false)
            .is_err()
    );
    assert!(
        AArch64InlineAsmReg::x0
            .validate(InlineAsmArch::AArch64, arm.relocation_model, &empty_features, &arm, false)
            .is_ok()
    );
}
