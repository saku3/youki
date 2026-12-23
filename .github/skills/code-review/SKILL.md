---
name: code-review
description: Review youki pull requests for runtime regressions. Use during GitHub Copilot code review to trace process settings, mounts, cgroups, and regression tests across crates.
---

# Reviewing youki pull requests

Compare base and head. Identify the behavior the PR intends to change, then
follow the affected callers through to the observable result. Apply only the
sections relevant to the diff. All paths start at the repository root.

For runtime changes, read [THREAT_MODEL.md](../../../THREAT_MODEL.md). Use
the applicable OCI requirement, a documented youki decision, or an existing
test to establish expected behavior. Treat runc and crun as compatibility
evidence. A difference alone does not establish a bug. If the contract is
unclear and two interpretations affect users, ask one focused question.

## Process settings and exec

- Trace a changed flag from `crates/liboci-cli/src` through
  `crates/youki/src/commands` into `crates/libcontainer/src/container`.
  Compare `init_builder.rs` with `tenant_builder.rs` for shared fields.
- In `adapt_spec_for_tenant`, trace the paths with and without `--process`
  separately. Identify the source of the changed field (bundle, saved state,
  process JSON, or CLI), override order, validation, and final application in
  `crates/libcontainer/src/process`.
  Check omitted and explicit values, including zero or empty where meaningful.
- Check that a partial override preserves unrelated settings. For example,
  check which GID `exec --user 0` uses when the spec sets a nonzero GID.
  Derive fallback behavior separately for each field in a process file.
- For changes to pipes or file descriptors, trace which process owns each
  end after a fork, when readers see EOF on success and failure, and which
  descriptors should survive exec. Account for `--preserve-fds`.
- For error changes, check which exit status and message reach the caller.
  Docker uses runtime error text to distinguish missing commands from files
  that exist but cannot be executed.

## Mounts and devices

- In `crates/libcontainer/src/rootfs`, distinguish the configured mount
  source and options from the destination and rootfs contents. Trace which
  object is actually mounted or modified and which flags remain in effect.
- For device setup, distinguish a bind of all of `/dev`, a tmpfs at `/dev`,
  and a bind of only `/dev/pts`. Check both the container's visible devices
  and whether setup changes the bind source or drops a requested read-only flag.

## Cgroups

- Start at `crates/libcgroups/src/common.rs`. Derive the actual manager from
  the hierarchy, path, and flags. On cgroup v2, an absolute path selects
  cgroupfs even with the systemd flag. Verify which branch a test exercises.
- Follow a changed limit through the relevant controller, systemd properties,
  and any subsequent `unified` writes. Check the effective controller value
  or the process's actual cgroup membership. For rootless changes, distinguish
  unavailable delegation from failure to apply an explicitly requested limit.

## Regression evidence and comments

- Look for an assertion that would fail with the old behavior. Use unit tests
  for value selection and existing runtime tests for observable effects.
  For [contest](../../../tests/contest/contest/README.md), check registration,
  cleanup, and that a supported host fails on wrong results instead of skipping.
- Report concrete problems introduced or worsened by this diff. Anchor each
  comment to a changed line, give the triggering input and observed or inferred
  effect, and suggest a minimal correction or discriminating assertion.
  Distinguish tests run from tests inspected. Skip style nits and duplicate
  findings. If the evidence supports no finding, leave no inline comment.
- Keep potential vulnerability details out of public review comments.
  Refer maintainers to [SECURITY.md](../../../SECURITY.md) for private handling.
