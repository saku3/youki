//! Common checks that run before every named runtimetest.
//!
//! Each submodule covers one area of the OCI configuration and derives its
//! expectations from the spec. To add an area, add a submodule with a
//! `validate` function and list it in `CHECKS`.

mod default_fs;

use anyhow::Result;
use oci_spec::runtime::Spec;

type Check = fn(&Spec) -> Result<()>;

const CHECKS: &[(&str, Check)] = &[("Default filesystems", default_fs::validate)];

/// Report every violated invariant to stderr, which makes the test fail.
pub fn validate_all(spec: &Spec) {
    for failure in failures(CHECKS, spec) {
        eprintln!("{failure}");
    }
}

/// Run all the checks, so that one violation does not hide another.
fn failures(checks: &[(&str, Check)], spec: &Spec) -> Vec<String> {
    checks
        .iter()
        .filter_map(|(name, check)| {
            let err = check(spec).err()?;
            Some(format!("{name} invariant failed: {err:#}"))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use anyhow::bail;

    use super::*;

    #[test]
    fn a_failure_does_not_stop_later_checks() {
        let checks: &[(&str, Check)] = &[
            ("First", |_| bail!("a")),
            ("Second", |_| Ok(())),
            ("Third", |_| bail!("b")),
        ];
        assert_eq!(
            failures(checks, &Spec::default()),
            ["First invariant failed: a", "Third invariant failed: b"]
        );
    }
}
