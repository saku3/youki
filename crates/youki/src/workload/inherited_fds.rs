//! libcontainer does not close the fds that the container process must not
//! inherit. It sets close-on-exec on them (every fd except stdio and the
//! preserved fds) and relies on the execve of the workload. An executor that
//! runs the workload inside the init process never calls execve, so the fds
//! would stay open until the container exits.

use std::os::fd::{BorrowedFd, RawFd};
use std::path::Path;

use nix::dir::Dir;
use nix::fcntl::{FcntlArg, FdFlag, fcntl};
use pathrs::flags::OpenFlags;
use pathrs::procfs::{ProcfsBase, ProcfsHandle};

/// Closes the fds that an execve would have closed.
///
/// Call this before the wasm runtime is set up, because the fds that the
/// runtime opens have close-on-exec too.
///
/// The log file is the only one of these fds that is still used after this
/// point: the runtime and the executor keep logging through the same
/// subscriber. Closing it would let those writes go to whatever fd is opened
/// next under the same number, so it is replaced with a duplicate of stderr.
///
/// This is best effort. When the fds cannot be listed, they are left open as
/// before and the workload still runs.
pub fn close_cloexec_fds() {
    let fds = match cloexec_fds() {
        Ok(fds) => fds,
        Err(err) => {
            tracing::warn!(%err, "failed to list the open fds, the inherited fds are left open");
            return;
        }
    };

    let mut keep = None;
    if let Some(fd) = crate::observability::log_file_fd() {
        // If there is no usable stderr, the log file itself stays open.
        let _ = unsafe { nix::libc::dup2(nix::libc::STDERR_FILENO, fd) };
        keep = Some(fd);
    }

    for fd in fds {
        if Some(fd) != keep {
            // An error here means that the fd is already closed.
            let _ = unsafe { nix::libc::close(fd) };
        }
    }
}

// Lists the open fds (other than stdio) that have close-on-exec set.
fn cloexec_fds() -> Result<Vec<RawFd>, Box<dyn std::error::Error>> {
    // The rootfs is controlled by the user and may have a fake /proc, so go
    // through pathrs like libcontainer does.
    let dir = ProcfsHandle::new()?.open(
        ProcfsBase::ProcSelf,
        Path::new("fd"),
        OpenFlags::O_DIRECTORY | OpenFlags::O_CLOEXEC,
    )?;
    let fds = Dir::from_fd(dir.into())?
        .into_iter()
        .filter_map(|entry| entry.ok())
        .filter_map(|entry| entry.file_name().to_str().ok()?.parse::<RawFd>().ok())
        .filter(|&fd| fd > nix::libc::STDERR_FILENO)
        .filter(|&fd| {
            // The fd of the directory stream is in the list too, but it is
            // already closed when this function returns.
            fcntl(unsafe { BorrowedFd::borrow_raw(fd) }, FcntlArg::F_GETFD)
                .is_ok_and(|flags| FdFlag::from_bits_retain(flags).contains(FdFlag::FD_CLOEXEC))
        })
        .collect();
    Ok(fds)
}

#[cfg(test)]
mod tests {
    use std::fs::{File, read_to_string};
    use std::os::fd::{AsRawFd, IntoRawFd};

    use anyhow::Result;
    use libcontainer::test_utils::test_in_child_process;

    use super::*;
    use crate::observability::{self, ObservabilityConfig, log_file_fd};

    fn is_open(fd: RawFd) -> bool {
        fcntl(unsafe { BorrowedFd::borrow_raw(fd) }, FcntlArg::F_GETFD).is_ok()
    }

    #[test]
    fn cloexec_fds_lists_only_close_on_exec_fds() {
        // std opens files with close-on-exec, and dup clears it.
        let cloexec = std::fs::File::open("/dev/null").unwrap();
        let inherited = nix::unistd::dup(&cloexec).unwrap();

        let fds = cloexec_fds().unwrap();

        assert!(fds.contains(&cloexec.as_raw_fd()));
        assert!(!fds.contains(&inherited.as_raw_fd()));
        assert!(fds.iter().all(|&fd| fd > 2));
    }

    #[test]
    fn close_cloexec_fds_closes_fds_and_redirects_log() -> Result<()> {
        test_in_child_process(|| {
            // The fds that are already open have close-on-exec too, including
            // the channel that reports the result of this closure. Keep them.
            for fd in cloexec_fds().unwrap() {
                // This fails for the fd that was used to list the fds.
                let fd = unsafe { BorrowedFd::borrow_raw(fd) };
                let _ = fcntl(fd, FcntlArg::F_SETFD(FdFlag::empty()));
            }

            let dir = tempfile::tempdir().unwrap();
            let log_path = dir.path().join("youki.log");
            let stderr_path = dir.path().join("stderr");
            nix::unistd::dup2_stderr(File::create(&stderr_path).unwrap()).unwrap();
            observability::init(ObservabilityConfig {
                log_file: Some(log_path.clone()),
                log_level: Some("error".to_string()),
                ..Default::default()
            })
            .unwrap();
            let log_fd = log_file_fd().unwrap();

            // Raw fds, because close_cloexec_fds closes them behind the owner.
            let cloexec = File::open("/dev/null").unwrap().into_raw_fd();
            let inherited = nix::unistd::dup(File::open("/dev/null").unwrap()).unwrap();

            tracing::error!("logged before");
            close_cloexec_fds();
            tracing::error!("logged after");

            assert!(!is_open(cloexec));
            assert!(is_open(inherited.as_raw_fd()));
            assert!(is_open(log_fd));

            let log = read_to_string(&log_path).unwrap();
            assert!(log.contains("logged before"));
            assert!(!log.contains("logged after"));
            let stderr = read_to_string(&stderr_path).unwrap();
            assert!(!stderr.contains("logged before"));
            assert!(stderr.contains("logged after"));
            Ok(())
        })?;
        Ok(())
    }
}
