use std::collections::HashMap;
use std::ffi::{CStr, c_char, c_int};
use std::fs;
use std::panic;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const HOST_LINUX: c_int = 1;
const HOST_METAL: c_int = 2;
const HOST_WINDOWS: c_int = 4;
const HOST_XNU: c_int = 8;
const HOST_OPENBSD: c_int = 16;
const HOST_FREEBSD: c_int = 32;
const HOST_NETBSD: c_int = 64;

unsafe extern "C" {
    static __hostos: c_int;
    fn GetProgramExecutableName() -> *const c_char;
}

fn cosmo_is_linux() -> bool {
    (unsafe { __hostos } & HOST_LINUX) != 0
}
fn cosmo_is_windows() -> bool {
    (unsafe { __hostos } & HOST_WINDOWS) != 0
}
fn cosmo_is_xnu() -> bool {
    (unsafe { __hostos } & HOST_XNU) != 0
}
fn cosmo_os_label() -> &'static str {
    let h = unsafe { __hostos };
    if (h & HOST_LINUX) != 0 {
        "linux"
    } else if (h & HOST_WINDOWS) != 0 {
        "windows"
    } else if (h & HOST_XNU) != 0 {
        "xnu"
    } else if (h & HOST_FREEBSD) != 0 {
        "freebsd"
    } else if (h & HOST_OPENBSD) != 0 {
        "openbsd"
    } else if (h & HOST_NETBSD) != 0 {
        "netbsd"
    } else if (h & HOST_METAL) != 0 {
        "metal"
    } else {
        "unknown"
    }
}

fn main() {
    // 1. stdout + env::args
    let args: Vec<String> = std::env::args().collect();
    assert!(!args.is_empty(), "env::args should not be empty");
    println!("hello from full std Rust APE! arch={} args={:?}", std::env::consts::ARCH, args);

    // 2. Heap allocation (Vec, String, HashMap)
    let mut map = HashMap::new();
    for i in 1..=10 {
        map.insert(format!("k{i}"), i * i);
    }
    let squares: Vec<i32> = (1..=10).map(|i| map[&format!("k{i}")]).collect();
    let sum_sq: i32 = squares.iter().sum();
    assert_eq!(sum_sq, 385);
    println!("heap = ok (HashMap/Vec sum_sq={sum_sq})");

    // 3. Multithreading + Arc<Mutex<...>> + JoinHandle::join
    let acc = Arc::new(Mutex::new(0u64));
    let mut handles = Vec::new();
    for t in 1..=4u64 {
        let acc = Arc::clone(&acc);
        handles.push(thread::spawn(move || {
            let mut guard = acc.lock().unwrap();
            *guard += t * 10;
        }));
    }
    for h in handles {
        h.join().expect("thread join failed");
    }
    let total = *acc.lock().unwrap();
    assert_eq!(total, 100);
    println!("threads = ok (4 threads joined, total={total})");

    // 4. File I/O + cleanup
    let tmp_path = std::env::temp_dir().join(format!("cosmo_rust_std_demo_{}.txt", std::process::id()));
    let payload = "cosmopolitan-rust-std-file-io\n";
    fs::write(&tmp_path, payload).expect("fs::write failed");
    let read_back = fs::read_to_string(&tmp_path).expect("fs::read_to_string failed");
    assert_eq!(read_back, payload);
    fs::remove_file(&tmp_path).expect("fs::remove_file failed");
    println!("file_io = ok");

    // 5. io::Error formatting (exercises __xpg_strerror_r)
    let missing_path = "/nonexistent_cosmo_rust_probe_path_12345";
    let err = fs::File::open(missing_path).expect_err("expected ENOENT");
    let formatted = format!("{err}");
    assert!(!formatted.is_empty(), "formatted io::Error should be non-empty");
    println!("io_error_format = ok (kind={:?}, msg={formatted:?})", err.kind());

    // 6. Time (Instant::now & SystemTime::now)
    let t0 = Instant::now();
    thread::sleep(Duration::from_millis(5));
    let elapsed = t0.elapsed();
    assert!(elapsed >= Duration::from_millis(1));
    let epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("SystemTime before UNIX_EPOCH");
    assert!(epoch.as_secs() > 1_700_000_000);
    println!("time = ok (elapsed={elapsed:?}, unix_secs={})", epoch.as_secs());

    // 7. Unwinding (panic::catch_unwind)
    let caught = panic::catch_unwind(|| {
        panic!("unwind check");
    });
    assert!(caught.is_err(), "catch_unwind should catch panic");
    println!("catch_unwind = ok (caught=true)");

    // 8. Cosmopolitan runtime introspection
    let exe_ptr = unsafe { GetProgramExecutableName() };
    let exe_cstr = unsafe { CStr::from_ptr(exe_ptr) };
    let exe = exe_cstr.to_string_lossy();
    println!(
        "cosmo_introspection = ok (os={}, IsLinux={}, IsWindows={}, IsXnu={}, exe={exe})",
        cosmo_os_label(),
        cosmo_is_linux(),
        cosmo_is_windows(),
        cosmo_is_xnu(),
    );
}
