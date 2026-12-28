#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

static TMP_SEQ: AtomicUsize = AtomicUsize::new(0);

fn make_temp_dir(label: &str) -> PathBuf {
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "racepin_test_{}_{}_{}",
        label,
        std::process::id(),
        seq
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn racepin_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_racepin"))
}

fn compile_cpp(dir: &Path, name: &str, source: &str, extra_flags: &[&str]) -> PathBuf {
    let src_path = dir.join(format!("{name}.cpp"));
    let bin_path = dir.join(name);
    fs::write(&src_path, source).expect("write cpp source");
    let mut cmd = Command::new("g++");
    cmd.arg("-std=c++17")
        .arg("-O0")
        .arg("-g")
        .arg("-pthread")
        .args(extra_flags)
        .arg(&src_path)
        .arg("-o")
        .arg(&bin_path);
    let out = cmd.output().expect("invoke g++");
    assert!(
        out.status.success(),
        "g++ failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    bin_path
}

#[test]
fn test_struct_user_debugreg_offset() {
    let dir = make_temp_dir("offset");
    let src = r#"
#include <cstddef>
#include <cstdio>
#include <sys/user.h>
int main() {
    std::printf("%zu\n", offsetof(struct user, u_debugreg[0]));
    return 0;
}
"#;
    let bin = compile_cpp(&dir, "check_off", src, &[]);
    let out = Command::new(&bin).output().expect("run check_off");
    assert!(out.status.success());
    let off: usize = String::from_utf8_lossy(&out.stdout)
        .trim()
        .parse()
        .expect("parse offset");
    assert_eq!(off, 848, "struct user u_debugreg[0] offset must match 848");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_barrier_reproduces_check_then_act_race() {
    let dir = make_temp_dir("barrier_race");
    let src = r#"
#include <atomic>
#include <chrono>
#include <cstdio>
#include <mutex>
#include <thread>

std::mutex mu;
int balance = 100;

extern "C" __attribute__((noinline)) void before_deduct() {
    asm volatile("" ::: "memory");
}

extern "C" __attribute__((noinline)) void concurrent_withdraw() {
    asm volatile("" ::: "memory");
}

void thread_a() {
    bool ok = false;
    {
        std::lock_guard<std::mutex> lk(mu);
        ok = (balance >= 80);
    }
    if (ok) {
        before_deduct();
        std::lock_guard<std::mutex> lk(mu);
        balance -= 80;
    }
}

void thread_b() {
    // Delay slightly so natively thread_a always finishes long before thread_b runs.
    std::this_thread::sleep_for(std::chrono::milliseconds(10));
    concurrent_withdraw();
    std::lock_guard<std::mutex> lk(mu);
    if (balance >= 80) {
        balance -= 80;
    }
}

int main() {
    std::thread ta(thread_a);
    std::thread tb(thread_b);
    ta.join();
    tb.join();
    if (balance < 0) {
        std::fprintf(stderr, "OVERDRAFT_BUG balance=%d\n", balance);
        return 42;
    }
    return 0;
}
"#;
    let bin = compile_cpp(&dir, "bank_race", src, &[]);

    // 1. Verify native runs pass cleanly (race is hidden without racepin).
    for _ in 0..5 {
        let out = Command::new(&bin).output().expect("run native bank_race");
        assert_eq!(
            out.status.code(),
            Some(0),
            "native run unexpectedly failed without racepin"
        );
    }

    // 2. Verify `racepin symbols` discovers both functions.
    let sym_out = Command::new(racepin_bin())
        .args([
            "symbols",
            bin.to_str().unwrap(),
            "--filter",
            "deduct",
            "--json",
        ])
        .output()
        .expect("run racepin symbols");
    assert!(sym_out.status.success());
    let syms: Value = serde_json::from_slice(&sym_out.stdout).expect("parse symbols json");
    assert!(
        syms.as_array()
            .unwrap()
            .iter()
            .any(|s| s["raw_name"] == "before_deduct"),
        "expected before_deduct in symbols output: {syms}"
    );

    // 3. Run with `racepin barrier --release-order b-first --gap-ms 25`: 100% deterministic reproduction!
    for trial in 0..3 {
        let out = Command::new(racepin_bin())
            .args([
                "barrier",
                "--point-a",
                "before_deduct",
                "--point-b",
                "concurrent_withdraw",
                "--hold-ms",
                "2000",
                "--release-order",
                "b-first",
                "--gap-ms",
                "25",
                "--json",
                "--",
                bin.to_str().unwrap(),
            ])
            .output()
            .expect("run racepin barrier");
        assert!(
            out.status.success(),
            "trial {trial}: racepin failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let receipt: Value = serde_json::from_slice(&out.stdout).expect("parse receipt json");
        assert_eq!(receipt["verdict"], "triggered", "receipt: {receipt}");
        assert!(
            receipt["rendezvous_count"].as_u64().unwrap() >= 1,
            "receipt: {receipt}"
        );
        assert_eq!(
            receipt["exit_code"].as_i64(),
            Some(42),
            "expected overdraft exit code 42 on trial {trial}, receipt: {receipt}"
        );
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_tight_loop_50_hits_no_retrap() {
    let dir = make_temp_dir("loop50");
    let src = r#"
#include <cstdio>

static volatile int sink = 0;

extern "C" __attribute__((noinline)) void hot_step(int i) {
    sink += i;
}

int main() {
    for (int i = 0; i < 50; ++i) {
        hot_step(i);
    }
    return sink == 1225 ? 0 : 1;
}
"#;
    let bin = compile_cpp(&dir, "loop50", src, &[]);
    let out = Command::new(racepin_bin())
        .args([
            "delay",
            "--point",
            "hot_step",
            "--delay-ms",
            "0",
            "--json",
            "--",
            bin.to_str().unwrap(),
        ])
        .output()
        .expect("run racepin delay on loop50");
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let receipt: Value = serde_json::from_slice(&out.stdout).expect("parse receipt json");
    assert_eq!(receipt["verdict"], "triggered");
    assert_eq!(
        receipt["total_hits"].as_u64(),
        Some(50),
        "receipt: {receipt}"
    );
    assert_eq!(receipt["exit_code"].as_i64(), Some(0));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_barrier_timeout_auto_releases_safely() {
    let dir = make_temp_dir("timeout");
    let src = r#"
extern "C" __attribute__((noinline)) void point_a() {
    asm volatile("" ::: "memory");
}
extern "C" __attribute__((noinline)) void never_called() {
    asm volatile("" ::: "memory");
}
int main() {
    point_a();
    return 0;
}
"#;
    let bin = compile_cpp(&dir, "only_a", src, &[]);
    let t0 = Instant::now();
    let out = Command::new(racepin_bin())
        .args([
            "barrier",
            "--point-a",
            "point_a",
            "--point-b",
            "never_called",
            "--hold-ms",
            "150",
            "--json",
            "--",
            bin.to_str().unwrap(),
        ])
        .output()
        .expect("run racepin barrier timeout");
    let elapsed = t0.elapsed();
    assert!(out.status.success());
    assert!(
        elapsed >= Duration::from_millis(120) && elapsed < Duration::from_secs(3),
        "unexpected timeout duration: {elapsed:?}"
    );
    let receipt: Value = serde_json::from_slice(&out.stdout).expect("parse receipt json");
    assert_eq!(receipt["verdict"], "not_triggered", "receipt: {receipt}");
    assert_eq!(receipt["rendezvous_count"].as_u64(), Some(0));
    assert_eq!(receipt["timeout_releases"].as_u64(), Some(1));
    assert_eq!(receipt["hits_by_slot"][0].as_u64(), Some(1));
    assert_eq!(receipt["hits_by_slot"][1].as_u64(), Some(0));
    assert_eq!(receipt["exit_code"].as_i64(), Some(0));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_hold_external_control_dir_release() {
    let dir = make_temp_dir("hold_ctrl");
    let ctrl_dir = dir.join("ctrl");
    let src = r#"
extern "C" __attribute__((noinline)) void checkpoint() {
    asm volatile("" ::: "memory");
}
int main() {
    checkpoint();
    return 0;
}
"#;
    let bin = compile_cpp(&dir, "hold_target", src, &[]);

    let bin_str = bin.to_string_lossy().into_owned();
    let ctrl_str = ctrl_dir.to_string_lossy().into_owned();
    let rp = racepin_bin();
    let handle = std::thread::spawn(move || {
        Command::new(rp)
            .args([
                "hold",
                "--point",
                "checkpoint",
                "--control-dir",
                &ctrl_str,
                "--hold-ms",
                "5000",
                "--json",
                "--",
                &bin_str,
            ])
            .output()
            .expect("run racepin hold")
    });

    // Wait for ready.json to appear.
    let ready_path = ctrl_dir.join("ready.json");
    let deadline = Instant::now() + Duration::from_secs(3);
    while !ready_path.exists() {
        assert!(
            Instant::now() < deadline,
            "timed out waiting for ready.json"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    let ready_json: Value =
        serde_json::from_str(&fs::read_to_string(&ready_path).unwrap()).unwrap();
    assert_eq!(ready_json["hit_count"].as_u64(), Some(1));
    assert!(ready_json["tid"].as_i64().unwrap() > 0);

    // Hold briefly, then release via control file.
    std::thread::sleep(Duration::from_millis(40));
    fs::write(ctrl_dir.join("release"), "go\n").expect("write release file");

    let out = handle.join().expect("join racepin hold");
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let receipt: Value = serde_json::from_slice(&out.stdout).expect("parse receipt json");
    assert_eq!(receipt["verdict"], "triggered", "receipt: {receipt}");
    assert_eq!(receipt["external_releases"].as_u64(), Some(1));
    assert_eq!(receipt["timeout_releases"].as_u64(), Some(0));
    assert_eq!(receipt["exit_code"].as_i64(), Some(0));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_dwarf_file_line_pie_and_non_pie() {
    let dir = make_temp_dir("dwarf_pie");
    let src = r#"
volatile int x = 0;
int main() {
    x = 1;
    x = 2; // line 5
    x = 3;
    return x == 3 ? 0 : 1;
}
"#;
    for (name, flags) in [
        ("pie_bin", vec!["-fPIE", "-pie"]),
        ("nopie_bin", vec!["-fno-pie", "-no-pie"]),
    ] {
        let bin = compile_cpp(&dir, name, src, &flags);
        let loc = format!("{name}.cpp:5");
        let out = Command::new(racepin_bin())
            .args([
                "delay",
                "--point",
                &loc,
                "--delay-ms",
                "10",
                "--json",
                "--",
                bin.to_str().unwrap(),
            ])
            .output()
            .expect("run racepin on dwarf line");
        assert!(
            out.status.success(),
            "{name} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let receipt: Value = serde_json::from_slice(&out.stdout).expect("parse receipt json");
        assert_eq!(receipt["verdict"], "triggered", "{name} receipt: {receipt}");
        assert_eq!(
            receipt["total_hits"].as_u64(),
            Some(1),
            "{name} receipt: {receipt}"
        );
        assert_eq!(receipt["points"][0]["kind"], "dwarf_line");
        assert_eq!(receipt["exit_code"].as_i64(), Some(0));
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_attach_pid_hits_and_detaches_cleanly() {
    let dir = make_temp_dir("attach_pid");
    let ready_file = dir.join("ready");
    let stop_file = dir.join("stop");
    let src = r#"
#include <chrono>
#include <cstdio>
#include <fstream>
#include <sys/prctl.h>
#include <thread>

extern "C" __attribute__((noinline)) void attach_probe() {
    asm volatile("" ::: "memory");
}

static bool file_exists(const char* p) {
    std::ifstream f(p);
    return f.good();
}

int main(int argc, char** argv) {
    if (argc < 3) return 2;
    const char* ready_path = argv[1];
    const char* stop_path = argv[2];
    prctl(PR_SET_PTRACER, PR_SET_PTRACER_ANY, 0, 0, 0);
    {
        std::ofstream f(ready_path);
        f << "ok\n";
    }
    for (int i = 0; i < 1000 && !file_exists(stop_path); ++i) {
        attach_probe();
        std::this_thread::sleep_for(std::chrono::milliseconds(5));
    }
    std::printf("CLEAN_EXIT\n");
    std::fflush(stdout);
    return 0;
}
"#;
    let bin = compile_cpp(&dir, "attach_target", src, &[]);
    let mut child = Command::new(&bin)
        .arg(&ready_file)
        .arg(&stop_file)
        .stdout(std::process::Stdio::piped())
        .spawn()
        .expect("spawn attach_target");

    let deadline = Instant::now() + Duration::from_secs(3);
    while !ready_file.exists() {
        assert!(
            Instant::now() < deadline,
            "timed out waiting for target ready file"
        );
        std::thread::sleep(Duration::from_millis(10));
    }

    let pid_str = child.id().to_string();
    let out = Command::new(racepin_bin())
        .args([
            "attach",
            "--pid",
            &pid_str,
            "--duration-ms",
            "250",
            "--point",
            "attach_probe",
            "--delay-ms",
            "5",
            "--json",
        ])
        .output()
        .expect("run racepin attach");
    assert!(
        out.status.success(),
        "racepin attach failed: stdout={} stderr={}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let receipt: Value = serde_json::from_slice(&out.stdout).expect("parse attach receipt json");
    assert_eq!(receipt["verdict"], "triggered", "receipt: {receipt}");
    assert!(
        receipt["total_hits"].as_u64().unwrap_or(0) >= 1,
        "expected >=1 hit in attach mode, receipt: {receipt}"
    );

    // Target must still be running cleanly after detach.
    assert!(
        child.try_wait().expect("try_wait").is_none(),
        "target exited unexpectedly after racepin detach"
    );

    fs::write(&stop_file, "stop\n").expect("write stop marker");
    let finished = child.wait_with_output().expect("wait target");
    assert!(
        finished.status.success(),
        "target failed: {:?}",
        finished.status
    );
    assert!(
        String::from_utf8_lossy(&finished.stdout).contains("CLEAN_EXIT"),
        "missing CLEAN_EXIT marker: {}",
        String::from_utf8_lossy(&finished.stdout)
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_mangled_cpp_namespace_symbol() {
    let dir = make_temp_dir("mangled_cpp");
    let src = r#"
static volatile int acc = 0;

namespace demo {
namespace inner {
__attribute__((noinline)) void compute_step(int x) {
    acc += x;
    asm volatile("" ::: "memory");
}
}  // namespace inner
}  // namespace demo

int main() {
    demo::inner::compute_step(7);
    demo::inner::compute_step(35);
    return acc == 42 ? 0 : 1;
}
"#;
    let bin = compile_cpp(&dir, "mangled_bin", src, &[]);

    let sym_out = Command::new(racepin_bin())
        .args([
            "symbols",
            bin.to_str().unwrap(),
            "--filter",
            "compute_step",
            "--json",
        ])
        .output()
        .expect("run racepin symbols");
    assert!(
        sym_out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&sym_out.stderr)
    );
    let syms: Value = serde_json::from_slice(&sym_out.stdout).expect("parse symbols json");
    let matched = syms
        .as_array()
        .expect("symbols array")
        .iter()
        .find(|s| {
            s["demangled"]
                .as_str()
                .map(|d| d.contains("demo::inner::compute_step"))
                .unwrap_or(false)
        })
        .unwrap_or_else(|| panic!("expected demo::inner::compute_step in {syms}"));
    assert!(
        matched["raw_name"].as_str().unwrap_or("").starts_with("_Z"),
        "expected mangled C++ raw_name starting with _Z: {matched}"
    );

    let out = Command::new(racepin_bin())
        .args([
            "delay",
            "--point",
            "demo::inner::compute_step",
            "--delay-ms",
            "5",
            "--json",
            "--",
            bin.to_str().unwrap(),
        ])
        .output()
        .expect("run racepin delay on mangled C++ symbol");
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let receipt: Value = serde_json::from_slice(&out.stdout).expect("parse receipt json");
    assert_eq!(receipt["verdict"], "triggered", "receipt: {receipt}");
    assert_eq!(
        receipt["total_hits"].as_u64(),
        Some(2),
        "receipt: {receipt}"
    );
    assert_eq!(receipt["exit_code"].as_i64(), Some(0));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_exit_policy_and_child_outcome() {
    let dir = make_temp_dir("exit_policy");
    let src = r#"
#include <cstdlib>
#include <cstring>
__attribute__((noinline)) void hit_me() {
    asm volatile("" ::: "memory");
}
__attribute__((noinline)) void never_called() {
    asm volatile("" ::: "memory");
}
int main(int argc, char** argv) {
    hit_me();
    return (argc > 1 && std::strcmp(argv[1], "fail") == 0) ? 7 : 0;
}
"#;
    let bin = compile_cpp(&dir, "ep_bin", src, &[]);
    let bin_s = bin.to_str().unwrap();

    // (a) triggered + child exit 0 -> strict exits 0
    let o_ok = Command::new(racepin_bin())
        .args([
            "delay",
            "--point",
            "hit_me",
            "--delay-ms",
            "1",
            "--exit-policy",
            "strict",
            "--json",
            "--",
            bin_s,
        ])
        .output()
        .expect("strict ok");
    assert_eq!(
        o_ok.status.code(),
        Some(0),
        "stdout={}",
        String::from_utf8_lossy(&o_ok.stdout)
    );
    let j_ok: Value = serde_json::from_slice(&o_ok.stdout).unwrap();
    assert_eq!(j_ok["verdict"], "triggered");
    assert_eq!(j_ok["child_outcome"], "exited_zero");

    // (b) triggered + child exit 7 -> tool exits 0, child/strict exit 7
    for (policy, want) in [("tool", 0), ("child", 7), ("strict", 7)] {
        let o = Command::new(racepin_bin())
            .args([
                "delay",
                "--point",
                "hit_me",
                "--delay-ms",
                "1",
                "--exit-policy",
                policy,
                "--json",
                "--",
                bin_s,
                "fail",
            ])
            .output()
            .expect("policy fail");
        assert_eq!(
            o.status.code(),
            Some(want),
            "policy={policy} stdout={}",
            String::from_utf8_lossy(&o.stdout)
        );
        let j: Value = serde_json::from_slice(&o.stdout).unwrap();
        assert_eq!(j["verdict"], "triggered");
        assert_eq!(j["child_outcome"], "exited_nonzero");
        assert_eq!(j["exit_code"], 7);
    }

    // (c) not_triggered + child exit 0 -> tool/child exit 0, strict exits 3
    for (policy, want) in [("tool", 0), ("child", 0), ("strict", 3)] {
        let o = Command::new(racepin_bin())
            .args([
                "delay",
                "--point",
                "never_called",
                "--delay-ms",
                "1",
                "--exit-policy",
                policy,
                "--json",
                "--",
                bin_s,
            ])
            .output()
            .expect("policy miss");
        assert_eq!(
            o.status.code(),
            Some(want),
            "policy={policy} stdout={}",
            String::from_utf8_lossy(&o.stdout)
        );
        let j: Value = serde_json::from_slice(&o.stdout).unwrap();
        assert_eq!(j["verdict"], "not_triggered");
        assert_eq!(j["child_outcome"], "exited_zero");
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_receipt_file_separates_child_stdout() {
    let dir = make_temp_dir("receipt_file");
    let src = r#"
#include <cstdio>
__attribute__((noinline)) void hit_me() {
    asm volatile("" ::: "memory");
}
int main() {
    hit_me();
    std::printf("CHILD_STDOUT_MARKER\n");
    std::fflush(stdout);
    return 0;
}
"#;
    let bin = compile_cpp(&dir, "rp_stdout_bin", src, &[]);
    let receipt_a = dir.join("nested").join("receipt_a.json");
    let o_sep = Command::new(racepin_bin())
        .args([
            "delay",
            "--point",
            "hit_me",
            "--delay-ms",
            "1",
            "--receipt",
            receipt_a.to_str().unwrap(),
            "--",
            bin.to_str().unwrap(),
        ])
        .output()
        .expect("run racepin with --receipt");
    assert_eq!(
        o_sep.status.code(),
        Some(0),
        "stderr={}",
        String::from_utf8_lossy(&o_sep.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&o_sep.stdout),
        "CHILD_STDOUT_MARKER\n"
    );
    let j_a: Value = serde_json::from_str(&fs::read_to_string(&receipt_a).expect("read receipt_a"))
        .expect("parse receipt_a");
    assert_eq!(j_a["verdict"], "triggered");
    assert_eq!(j_a["child_outcome"], "exited_zero");

    // Passing --receipt AND --json writes both the file and stdout.
    let receipt_b = dir.join("receipt_b.json");
    let o_both = Command::new(racepin_bin())
        .args([
            "delay",
            "--point",
            "hit_me",
            "--delay-ms",
            "1",
            "--receipt",
            receipt_b.to_str().unwrap(),
            "--json",
            "--",
            bin.to_str().unwrap(),
        ])
        .output()
        .expect("run racepin with --receipt --json");
    assert_eq!(
        o_both.status.code(),
        Some(0),
        "stderr={}",
        String::from_utf8_lossy(&o_both.stderr)
    );
    let stdout_both = String::from_utf8_lossy(&o_both.stdout);
    assert!(
        stdout_both.starts_with("CHILD_STDOUT_MARKER\n"),
        "stdout={stdout_both}"
    );
    let json_start = stdout_both.find('{').expect("expected JSON in stdout");
    let j_out: Value = serde_json::from_str(&stdout_both[json_start..]).expect("parse stdout json");
    let j_b: Value = serde_json::from_str(&fs::read_to_string(&receipt_b).expect("read receipt_b"))
        .expect("parse receipt_b");
    assert_eq!(j_out["verdict"], "triggered");
    assert_eq!(j_b["verdict"], "triggered");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn multilingual_readme_and_static_site_contract() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let base = "https://runtwice.github.io/racepin/";
    let locales = [
        "en", "zh-CN", "zh-TW", "ja", "ko", "es", "fr", "de", "pt-BR",
    ];
    let urls: Vec<(&str, String)> = locales
        .iter()
        .map(|loc| {
            let url = if *loc == "en" {
                base.to_string()
            } else {
                format!("{base}{loc}/")
            };
            (*loc, url)
        })
        .collect();

    for (loc, url) in &urls {
        let readme = if *loc == "en" {
            root.join("README.md")
        } else {
            root.join(format!("docs/{loc}/README.md"))
        };
        let rtext = fs::read_to_string(&readme).expect("read README");
        for other in &locales {
            if other == loc {
                continue;
            }
            let expected = if *loc == "en" {
                format!("docs/{other}/README.md")
            } else if *other == "en" {
                "../../README.md".to_string()
            } else {
                format!("../{other}/README.md")
            };
            assert!(
                rtext.contains(&format!("href=\"{expected}\"")),
                "{} missing link to {other}",
                readme.display()
            );
        }

        let html = if *loc == "en" {
            root.join("docs/index.html")
        } else {
            root.join(format!("docs/{loc}/index.html"))
        };
        let htext = fs::read_to_string(&html).expect("read html");
        assert!(htext.contains(&format!("lang=\"{loc}\"")));
        assert!(htext.contains(&format!("<link rel=\"canonical\" href=\"{url}\">")));
        assert!(htext.contains("class=\"lang-menu\""));
        assert!(htext.contains("property=\"og:image\""));
        assert!(htext.contains("name=\"twitter:card\" content=\"summary_large_image\""));
        assert!(htext.contains("class=\"table-scroll\""));
        for (alt_loc, alt_url) in &urls {
            assert!(htext.contains(&format!(
                "<link rel=\"alternate\" hreflang=\"{alt_loc}\" href=\"{alt_url}\">"
            )));
        }
        assert!(htext.contains(&format!(
            "<link rel=\"alternate\" hreflang=\"x-default\" href=\"{base}\">"
        )));
        let prefix = if *loc == "en" { "" } else { "../" };
        for asset in [
            "style.css",
            "logo-light.svg",
            "logo-dark.svg",
            "favicon.svg",
            "og-image.png",
        ] {
            let p = html.parent().unwrap().join(format!("{prefix}{asset}"));
            assert!(p.is_file(), "missing asset {}", p.display());
        }
        assert!(htext.contains(&format!("srcset=\"{prefix}logo-dark.svg\"")));
    }

    let css = fs::read_to_string(root.join("docs/style.css")).expect("read style.css");
    for needle in [
        "RunTwice Design Language v1.0.0",
        "#0f172a",
        "prefers-color-scheme: dark",
        "#080e1a",
        "--rt-accent: #006b5b",
    ] {
        assert!(css.contains(needle), "style.css missing {needle}");
    }

    let og = fs::read(root.join("docs/og-image.png")).expect("read og-image.png");
    assert!(og.starts_with(b"\x89PNG\r\n\x1a\n"));
    let w = u32::from_be_bytes(og[16..20].try_into().unwrap());
    let h = u32::from_be_bytes(og[20..24].try_into().unwrap());
    assert_eq!((w, h), (1200, 630));

    let sitemap = fs::read_to_string(root.join("docs/sitemap.xml")).expect("read sitemap.xml");
    for (_, url) in &urls {
        assert!(sitemap.contains(&format!("<loc>{url}</loc>")));
    }
    let robots = fs::read_to_string(root.join("docs/robots.txt")).expect("read robots.txt");
    assert!(robots.contains(&format!("Sitemap: {base}sitemap.xml")));
}
