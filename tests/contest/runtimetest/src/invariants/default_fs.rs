//! The default filesystems of a Linux container, as checked by
//! `validateDefaultFS` of runtime-tools.

use std::path::Path;

use anyhow::{Context, Result, ensure};
use oci_spec::runtime::Spec;
use procfs::process::{MountInfo, Process};

/// <https://github.com/opencontainers/runtime-spec/blob/main/config-linux.md#default-filesystems>
const DEFAULT_FS: [(&str, &str); 4] = [
    ("/proc", "proc"),
    ("/sys", "sysfs"),
    ("/dev/pts", "devpts"),
    ("/dev/shm", "tmpfs"),
];

pub fn validate(_spec: &Spec) -> Result<()> {
    let observed = Process::myself()
        .and_then(|process| process.mountinfo())
        .context("read /proc/self/mountinfo")?;
    check(&observed.0)
}

fn check(observed: &[MountInfo]) -> Result<()> {
    for (path, fs_type) in DEFAULT_FS {
        let actual: Vec<&str> = observed
            .iter()
            .filter(|mount| mount.mount_point == Path::new(path))
            .map(|mount| mount.fs_type.as_str())
            .collect();
        ensure!(
            actual.contains(&fs_type),
            "{path}: expected filesystem type {fs_type}, got {actual:?}"
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mountinfo(mounts: &[(&str, &str)]) -> Vec<MountInfo> {
        mounts
            .iter()
            .map(|(path, fs_type)| {
                let line = format!("21 10 0:19 / {path} rw - {fs_type} {fs_type} rw");
                MountInfo::from_line(&line).unwrap()
            })
            .collect()
    }

    #[test]
    fn missing_or_mistyped_filesystem_is_detected() {
        check(&mountinfo(&DEFAULT_FS)).unwrap();

        let missing = check(&mountinfo(&DEFAULT_FS[..3])).unwrap_err();
        assert_eq!(
            missing.to_string(),
            "/dev/shm: expected filesystem type tmpfs, got []"
        );

        let mistyped = [DEFAULT_FS[0], ("/sys", "tmpfs")];
        let mistyped = check(&mountinfo(&mistyped)).unwrap_err();
        assert_eq!(
            mistyped.to_string(),
            "/sys: expected filesystem type sysfs, got [\"tmpfs\"]"
        );
    }
}
