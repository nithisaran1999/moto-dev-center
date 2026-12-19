use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::process::Command;

#[test]
fn required_isolation_fails_closed_before_writing_any_snapshot() {
    let base = std::env::temp_dir().join(format!(
        "moto-publisher-isolation-fail-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&base);
    let projects = base.join("projects");
    let bridge = base.join("bridge");
    fs::create_dir_all(&projects).unwrap();
    fs::create_dir_all(&bridge).unwrap();
    fs::set_permissions(&bridge, fs::Permissions::from_mode(0o700)).unwrap();
    let gid = unsafe { libc::getegid() };
    let status = Command::new(env!("CARGO_BIN_EXE_moto-workspace-publisher"))
        .env("MOTO_PROJECT_ROOTS", &projects)
        .env("MOTO_WORKSPACE_METADATA_DIR", &bridge)
        .env("MOTO_WORKSPACE_METADATA_GROUP", gid.to_string())
        .env("MOTO_WORKSPACE_REQUIRE_ISOLATION", "true")
        .env("RUST_LOG", "error")
        .output()
        .expect("run publisher");
    assert!(
        !status.status.success(),
        "required isolation must fail closed when CAP_SETGID is unavailable"
    );
    let output_text = format!(
        "{}{}",
        String::from_utf8_lossy(&status.stdout),
        String::from_utf8_lossy(&status.stderr)
    );
    assert!(
        output_text.contains("least-privilege isolation failed")
            || output_text.contains("supplementary groups"),
        "unexpected output: {output_text}"
    );
    assert!(
        !bridge.join("snapshot.json").exists(),
        "publisher must not write a snapshot after isolation failure"
    );
    let _ = fs::remove_dir_all(&base);
}
