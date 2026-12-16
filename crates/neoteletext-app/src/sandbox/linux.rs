//! The Linux sandbox: Landlock for files and the network, a seccomp filter
//! for processes and sockets (REQ-SEC-017, decision E.33 layer 5).

use super::{Policy, SandboxError};
use landlock::{
    ABI, Access, AccessFs, AccessNet, LandlockStatus, PathBeneath, PathFd, Ruleset, RulesetAttr, RulesetCreatedAttr,
    RulesetStatus,
};
#[cfg(not(target_arch = "arm"))]
use seccompiler::{
    BpfProgram, SeccompAction, SeccompCmpArgLen, SeccompCmpOp, SeccompCondition, SeccompFilter, SeccompRule, TargetArch,
};
#[cfg(not(target_arch = "arm"))]
use std::collections::BTreeMap;

#[cfg(any(target_arch = "arm", test))]
mod arm;

/// The newest Landlock ABI used: version 4 adds TCP restrictions.
const LANDLOCK_ABI: ABI = ABI::V4;

/// Whether Landlock restricted TCP: what the kernel applied of the ruleset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Network {
    /// Landlock's network rules (ABI 4 and later) are in force.
    Restricted,
    /// The kernel's Landlock has no network rules, or the policy allows the network.
    Unrestricted,
}

/// What Landlock or the kernel said when a step of the ruleset failed.
fn landlock_failed(error: impl core::fmt::Display) -> SandboxError {
    SandboxError::Landlock(error.to_string())
}

/// What seccompiler or the kernel said when the filter failed.
fn seccomp_failed(error: impl core::fmt::Display) -> SandboxError {
    SandboxError::Seccomp(error.to_string())
}

fn landlock(policy: Policy<'_>) -> Result<Network, SandboxError> {
    let mut ruleset = Ruleset::default().handle_access(AccessFs::from_all(LANDLOCK_ABI)).map_err(landlock_failed)?;
    if !policy.network {
        ruleset = ruleset.handle_access(AccessNet::from_all(LANDLOCK_ABI)).map_err(landlock_failed)?;
    }
    let mut created = ruleset.create().map_err(landlock_failed)?;
    for directory in policy.readable {
        let fd = PathFd::new(directory).map_err(landlock_failed)?;
        created = created.add_rule(PathBeneath::new(fd, AccessFs::from_read(LANDLOCK_ABI))).map_err(landlock_failed)?;
    }
    if let Some(directory) = policy.writable_directory {
        let fd = PathFd::new(directory).map_err(landlock_failed)?;
        created = created.add_rule(PathBeneath::new(fd, AccessFs::from_all(LANDLOCK_ABI))).map_err(landlock_failed)?;
    }
    let status = created.restrict_self().map_err(landlock_failed)?;
    // A kernel older than the newest ABI enforces part of the ruleset: its
    // file rules always, its TCP rules only from ABI 4 (DEC-2351).
    let network = match status.landlock {
        LandlockStatus::Available { effective_abi, .. } if !policy.network && effective_abi >= ABI::V4 => {
            Network::Restricted
        }
        _ => Network::Unrestricted,
    };
    match status.ruleset {
        RulesetStatus::FullyEnforced | RulesetStatus::PartiallyEnforced => Ok(network),
        RulesetStatus::NotEnforced => Err(SandboxError::LandlockUnsupported),
    }
}

#[cfg(not(target_arch = "arm"))]
/// The architectures seccompiler can write filters for; `None` on the
/// others (IMPLEMENTATION-LOG.md decision 38). 32-bit Arm's filter is
/// written by hand (`arm`).
fn target_arch() -> Option<TargetArch> {
    if cfg!(target_arch = "x86_64") {
        Some(TargetArch::x86_64)
    } else if cfg!(target_arch = "aarch64") {
        Some(TargetArch::aarch64)
    } else if cfg!(target_arch = "riscv64") {
        Some(TargetArch::riscv64)
    } else {
        None
    }
}

#[cfg(not(target_arch = "arm"))]
/// A system call number as seccompiler's rule key.
#[allow(clippy::useless_conversion, reason = "c_long is 64 bits here but 32 bits on 32-bit Arm")]
fn number(syscall: libc::c_long) -> i64 {
    i64::from(syscall)
}

#[cfg(any(not(target_arch = "arm"), test))]
/// Whether a process may run where no seccomp filter exists for the
/// architecture (REQ-SEC-017, DEC-2351 version 3): a sandbox that cannot
/// keep a process with no network rights off the network is not applied,
/// so the program refuses unless told to continue. Landlock's network
/// rules, even when in force (`network`), cover TCP connect and bind
/// alone, so they do not keep such a process off the network: UDP and raw
/// sockets stay open without the filter (TODO-7861).
fn unfiltered(policy_network: bool, network: Network) -> Result<(), SandboxError> {
    let _ = network;
    if policy_network { Ok(()) } else { Err(SandboxError::NetworkUnrestricted) }
}

/// The seccomp filter for `policy`: 32-bit Arm's written by hand (`arm`,
/// TODO-7861 item 2), seccompiler's elsewhere.
#[cfg(target_arch = "arm")]
fn seccomp(policy: Policy<'_>, _landlock_network: Network) -> Result<(), SandboxError> {
    seccompiler::apply_filter(&arm::filter(policy.network)).map_err(seccomp_failed)
}

#[cfg(not(target_arch = "arm"))]
fn seccomp(policy: Policy<'_>, network: Network) -> Result<(), SandboxError> {
    let Some(arch) = target_arch() else {
        unfiltered(policy.network, network)?;
        eprintln!(
            "neottx: note: no seccomp filter exists for this architecture; only the Landlock sandbox applies (REQ-SEC-017)"
        );
        return Ok(());
    };
    let mut rules: BTreeMap<i64, Vec<SeccompRule>> = BTreeMap::new();
    // Starting programs and debugging other processes.
    for syscall in [libc::SYS_execve, libc::SYS_execveat, libc::SYS_ptrace, libc::SYS_process_vm_writev] {
        rules.insert(number(syscall), vec![]);
    }
    #[cfg(target_arch = "x86_64")]
    for syscall in [libc::SYS_fork, libc::SYS_vfork] {
        rules.insert(number(syscall), vec![]);
    }
    // clone() is allowed only for threads (CLONE_THREAD set).
    let process_clone = SeccompRule::new(vec![
        SeccompCondition::new(0, SeccompCmpArgLen::Qword, SeccompCmpOp::MaskedEq(libc::CLONE_THREAD as u64), 0)
            .map_err(seccomp_failed)?,
    ])
    .map_err(seccomp_failed)?;
    rules.insert(number(libc::SYS_clone), vec![process_clone]);
    if !policy.network {
        for syscall in [libc::SYS_socket, libc::SYS_connect, libc::SYS_bind, libc::SYS_listen, libc::SYS_accept4] {
            rules.insert(number(syscall), vec![]);
        }
    }
    let filter = SeccompFilter::new(rules, SeccompAction::Allow, SeccompAction::Errno(libc::EPERM as u32), arch)
        .map_err(seccomp_failed)?;
    let program: BpfProgram = filter.try_into().map_err(|e: seccompiler::BackendError| seccomp_failed(e))?;
    seccompiler::apply_filter(&program).map_err(seccomp_failed)?;
    // clone3 cannot be inspected; answering "not implemented" makes the
    // C library fall back to clone, which the rule above checks.
    let mut clone3 = BTreeMap::new();
    clone3.insert(number(libc::SYS_clone3), vec![]);
    let filter = SeccompFilter::new(clone3, SeccompAction::Allow, SeccompAction::Errno(libc::ENOSYS as u32), arch)
        .map_err(seccomp_failed)?;
    let program: BpfProgram = filter.try_into().map_err(|e: seccompiler::BackendError| seccomp_failed(e))?;
    seccompiler::apply_filter(&program).map_err(seccomp_failed)
}

pub(super) fn apply(policy: Policy<'_>) -> Result<(), SandboxError> {
    let network = landlock(policy)?;
    seccomp(policy, network)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// DEC-2351 version 3 (TODO-7861): where no seccomp filter exists, a
    /// process with no network rights is refused even when Landlock 4 or
    /// later restricts TCP, since Landlock's network rules cover TCP
    /// connect and bind alone and leave UDP and raw sockets open; a
    /// process the policy lets onto the network runs.
    #[test]
    fn no_filter_refuses_a_process_without_the_network_whatever_landlock_does() {
        assert!(
            matches!(unfiltered(false, Network::Restricted), Err(SandboxError::NetworkUnrestricted)),
            "Landlock 4 and later"
        );
        assert!(
            matches!(unfiltered(false, Network::Unrestricted), Err(SandboxError::NetworkUnrestricted)),
            "older Landlock"
        );
        assert!(
            unfiltered(true, Network::Restricted).is_ok() && unfiltered(true, Network::Unrestricted).is_ok(),
            "the network allowed"
        );
    }
}
