use crate::spec::{
    Cc, FramePointer, LinkerFlavor, Lld, Os, PanicStrategy, RelocModel, RelroLevel, StackProbeType,
    TargetOptions, cvs,
};

pub(crate) fn opts() -> TargetOptions {
    TargetOptions {
        os: Os::Cosmo,
        families: cvs!["unix"],
        executables: true,
        dynamic_linking: false,
        position_independent_executables: false,
        static_position_independent_executables: false,
        relocation_model: RelocModel::Static,
        relro_level: RelroLevel::None,
        has_rpath: false,
        crt_static_default: true,
        crt_static_respected: true,
        // Cosmopolitan builds with `-mno-tls-direct-seg-refs` and manages its
        // own Thread Information Block; disable native ELF TLS so `std` falls
        // back to `pthread_key_create`.
        has_thread_local: false,
        // Cosmopolitan relies on frame pointers (`-fno-omit-frame-pointer`) for
        // stack unwinding and `--ftrace` instrumentation.
        frame_pointer: FramePointer::Always,
        default_uwtable: true,
        // `libcosmo.a` provides LLVM libunwind `_Unwind_*` and APE linker
        // scripts emit `.eh_frame_hdr` and `.gcc_except_table`.
        panic_strategy: PanicStrategy::Unwind,
        linker_flavor: LinkerFlavor::Gnu(Cc::Yes, Lld::No),
        // `*-unknown-cosmo-cc` (`cosmocross`) supplies Cosmopolitan's CRT
        // objects, linker scripts, and `-lcosmo`.
        no_default_libraries: false,
        exe_suffix: ".com".into(),
        stack_probes: StackProbeType::Inline,
        ..Default::default()
    }
}
