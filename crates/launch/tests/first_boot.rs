//! **The first-boot program, run against an engine that fails on cue**
//! (`packaging/first-boot.sh`) [author, 2026-11-28]: a step that fails
//! once is tried again, a step that keeps failing is named with its last
//! line, and a run with no image named takes the one recorded.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("rhtn-first-boot-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("bin")).unwrap();
    d
}

/// **An engine in `podman`'s place**: `pull` fails the first `fail_pulls`
/// times, `run` succeeds, and `inspect` says whether the node is running.
/// Every call is written down.
fn engine(dir: &Path, fail_pulls: usize, running: bool) {
    let script = format!(
        "#!/bin/sh\n\
         echo \"$*\" >> \"{d}/asked\"\n\
         case \"$1\" in\n\
         \x20 pull)\n\
         \x20   n=$(cat \"{d}/pulls\" 2> /dev/null || echo 0); n=$((n + 1)); echo $n > \"{d}/pulls\"\n\
         \x20   if [ \"$n\" -le {fail_pulls} ]; then echo 'trying to pull'; echo \"Error: registry said no ($n)\"; exit 125; fi ;;\n\
         \x20 inspect) echo {running} ;;\n\
         \x20 logs) echo 'rhtnd: rhtnd.conf line 3: not a key this node reads' ;;\n\
         esac\n\
         exit 0\n",
        d = dir.display()
    );
    let at = dir.join("bin/podman");
    std::fs::write(&at, script).unwrap();
    std::fs::set_permissions(&at, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// Run the program in `dir`, its record there and its pauses none.
fn boot(dir: &Path, image: Option<&str>) -> (bool, String) {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../packaging/first-boot.sh");
    let mut c = Command::new("sh");
    c.arg(script);
    if let Some(i) = image {
        c.arg(i);
    }
    let path = format!(
        "{}:{}",
        dir.join("bin").display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let done = c
        .env("PATH", path)
        .env("RHTN_BOOT_DIR", dir)
        .env("RHTN_BOOT_PAUSE", "0")
        .output()
        .expect("sh runs");
    let status = std::fs::read_to_string(dir.join("status")).unwrap_or_default();
    (done.status.success(), status.trim().to_string())
}

fn asked(dir: &Path) -> Vec<String> {
    std::fs::read_to_string(dir.join("asked"))
        .unwrap_or_default()
        .lines()
        .map(String::from)
        .collect()
}

// functional: OPS-036
#[test]
fn a_pull_that_fails_once_is_tried_again_and_the_node_is_started() {
    let d = scratch("retry");
    engine(&d, 2, true);
    let (ok, status) = boot(&d, Some("reg.example/x/rhtnd:abc"));
    assert!(ok, "{status}");
    assert_eq!(status, "started");
    let said = asked(&d);
    assert_eq!(
        said.iter().filter(|l| l.starts_with("pull ")).count(),
        3,
        "two failures and the one that worked: {said:?}"
    );
    assert!(
        said.iter().any(|l| l
            == "run -d --name rhtnd --restart=always --network=host -v /var/lib/rhtn:/var/lib/rhtn reg.example/x/rhtnd:abc"),
        "{said:?}"
    );
    let _ = std::fs::remove_dir_all(&d);
}

// functional: OPS-036
#[test]
fn a_pull_that_keeps_failing_is_named_with_its_last_line_and_nothing_is_started() {
    let d = scratch("pull");
    engine(&d, 99, true);
    let (ok, status) = boot(&d, Some("reg.example/x/rhtnd:abc"));
    assert!(!ok);
    assert_eq!(
        status, "failed:pull Error: registry said no (4)",
        "four attempts and no fifth"
    );
    assert!(!asked(&d).iter().any(|l| l.starts_with("run ")));

    // **and a second run, with no image named, takes the one recorded**:
    // what a client asks for when its person says to try again
    engine(&d, 0, true);
    let (ok, status) = boot(&d, None);
    assert!(ok, "{status}");
    assert_eq!(status, "started");
    assert!(
        asked(&d)
            .iter()
            .any(|l| l.ends_with(" reg.example/x/rhtnd:abc") && l.starts_with("run ")),
        "{:?}",
        asked(&d)
    );
    let _ = std::fs::remove_dir_all(&d);
}

// functional: OPS-036
#[test]
fn a_node_that_starts_and_exits_is_named_with_what_it_said() {
    let d = scratch("exited");
    engine(&d, 0, false);
    let (ok, status) = boot(&d, Some("reg.example/x/rhtnd:abc"));
    assert!(!ok);
    assert_eq!(
        status,
        "failed:exited rhtnd: rhtnd.conf line 3: not a key this node reads"
    );
    // nothing named and nothing recorded is a refusal, not a guess
    let empty = scratch("none");
    engine(&empty, 0, true);
    let (ok, status) = boot(&empty, None);
    assert!(!ok);
    assert_eq!(status, "");
    let _ = std::fs::remove_dir_all(&d);
    let _ = std::fs::remove_dir_all(&empty);
}
