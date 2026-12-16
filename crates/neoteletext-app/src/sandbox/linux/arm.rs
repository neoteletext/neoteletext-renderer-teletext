//! The seccomp filter for 32-bit Arm (TODO-7861 item 2, DEC-2351 version
//! 3), written here as classic BPF because seccompiler writes filters for
//! x86-64, 64-bit Arm and RISC-V only. It holds the same rules as the other
//! architectures' filter (`super::seccomp`): no program started, no other
//! process traced or written, no process made but threads, `clone3`
//! answered "not implemented", and for a process without network rights
//! no socket made, connected, bound, listened on or accepted. It is built
//! on every architecture, so its decisions are tested anywhere; it is
//! applied only on 32-bit Arm.
//!
//! The formats: `struct seccomp_data` and the return values are the
//! kernel's `include/uapi/linux/seccomp.h`; the instruction codes are
//! `include/uapi/linux/bpf_common.h` and `filter.h`; the system call
//! numbers are the Arm EABI's, `arch/arm/tools/syscall.tbl` (asserted
//! against the C library's when built for Arm).

use seccompiler::{BpfProgram, sock_filter};

/// `AUDIT_ARCH_ARM`: `EM_ARM` (40, 0x28) with `__AUDIT_ARCH_LE`
/// (`include/uapi/linux/audit.h`, `elf-em.h`).
pub(super) const AUDIT_ARCH_ARM: u32 = 0x28 | 0x4000_0000;

/// Where `struct seccomp_data` holds the system call's number, the
/// architecture and the first argument's low word (32-bit Arm is little
/// endian): `nr` at 0, `arch` at 4, `instruction_pointer` at 8, `args` from
/// 16.
const NUMBER_AT: u32 = 0;
const ARCHITECTURE_AT: u32 = 4;
const FIRST_ARGUMENT_AT: u32 = 16;

/// The filter's results (`SECCOMP_RET_*`).
pub(super) const ALLOW: u32 = 0x7fff_0000;
pub(super) const ERRNO: u32 = 0x0005_0000;
pub(super) const KILL_PROCESS: u32 = 0x8000_0000;

/// Classic BPF instruction codes: load a word at an absolute offset, jump
/// when equal, when any bit is set or when at least, and return.
const LOAD_WORD: u16 = 0x20;
const JUMP_EQUAL: u16 = 0x15;
const JUMP_ANY_BIT: u16 = 0x45;
const JUMP_AT_LEAST: u16 = 0x35;
const RETURN: u16 = 0x06;

/// The Arm EABI's system call numbers the filter names.
pub(super) mod number {
    pub const FORK: u32 = 2;
    pub const EXECVE: u32 = 11;
    pub const PTRACE: u32 = 26;
    pub const CLONE: u32 = 120;
    pub const VFORK: u32 = 190;
    pub const SOCKET: u32 = 281;
    pub const BIND: u32 = 282;
    pub const CONNECT: u32 = 283;
    pub const LISTEN: u32 = 284;
    pub const ACCEPT4: u32 = 366;
    pub const PROCESS_VM_WRITEV: u32 = 377;
    pub const EXECVEAT: u32 = 387;
    pub const CLONE3: u32 = 435;
    /// Where the old ABI's numbers begin (`__NR_OABI_SYSCALL_BASE`): a
    /// kernel built with its compatibility would otherwise let a call by
    /// an old number past every rule, so every such number is refused.
    pub const OLD_ABI_BASE: u32 = 0x0090_0000;
}

#[cfg(target_arch = "arm")]
const _: () = {
    use number::{
        ACCEPT4, BIND, CLONE, CLONE3, CONNECT, EXECVE, EXECVEAT, FORK, LISTEN, PROCESS_VM_WRITEV, PTRACE, SOCKET, VFORK,
    };
    assert!(libc::SYS_fork as u32 == FORK && libc::SYS_execve as u32 == EXECVE && libc::SYS_ptrace as u32 == PTRACE);
    assert!(libc::SYS_clone as u32 == CLONE && libc::SYS_vfork as u32 == VFORK && libc::SYS_socket as u32 == SOCKET);
    assert!(libc::SYS_bind as u32 == BIND && libc::SYS_connect as u32 == CONNECT && libc::SYS_listen as u32 == LISTEN);
    assert!(libc::SYS_accept4 as u32 == ACCEPT4 && libc::SYS_process_vm_writev as u32 == PROCESS_VM_WRITEV);
    assert!(libc::SYS_execveat as u32 == EXECVEAT && libc::SYS_clone3 as u32 == CLONE3);
};

/// `CLONE_THREAD` (`include/uapi/linux/sched.h`).
const CLONE_THREAD: u32 = 0x0001_0000;
/// The errors returned: `EPERM` for a refused call, `ENOSYS` for `clone3`,
/// so that the C library falls back to `clone`, which the filter checks.
const EPERM: u32 = 1;
const ENOSYS: u32 = 38;

fn instruction(code: u16, jt: u8, jf: u8, k: u32) -> sock_filter {
    sock_filter { code, jt, jf, k }
}

/// The filter for a process whose policy gives it the network or not.
pub(super) fn filter(network: bool) -> BpfProgram {
    use number::{
        ACCEPT4, BIND, CLONE, CLONE3, CONNECT, EXECVE, EXECVEAT, FORK, LISTEN, OLD_ABI_BASE, PROCESS_VM_WRITEV, PTRACE,
        SOCKET, VFORK,
    };
    let mut refused = vec![FORK, VFORK, EXECVE, EXECVEAT, PTRACE, PROCESS_VM_WRITEV];
    if !network {
        refused.extend([SOCKET, CONNECT, BIND, LISTEN, ACCEPT4]);
    }
    let mut program = vec![
        // 0-2: another architecture's call is no call this filter can judge.
        instruction(LOAD_WORD, 0, 0, ARCHITECTURE_AT),
        instruction(JUMP_EQUAL, 1, 0, AUDIT_ARCH_ARM),
        instruction(RETURN, 0, 0, KILL_PROCESS),
        // 3-5: clone3's arguments are in memory a filter cannot read.
        instruction(LOAD_WORD, 0, 0, NUMBER_AT),
        instruction(JUMP_EQUAL, 0, 1, CLONE3),
        instruction(RETURN, 0, 0, ERRNO | ENOSYS),
        // 6-10: clone only for a thread; any other call goes on at 11.
        instruction(JUMP_EQUAL, 0, 4, CLONE),
        instruction(LOAD_WORD, 0, 0, FIRST_ARGUMENT_AT),
        instruction(JUMP_ANY_BIT, 0, 1, CLONE_THREAD),
        instruction(RETURN, 0, 0, ALLOW),
        instruction(RETURN, 0, 0, ERRNO | EPERM),
    ];
    program.push(instruction(LOAD_WORD, 0, 0, NUMBER_AT));
    for call in refused {
        program.push(instruction(JUMP_EQUAL, 0, 1, call));
        program.push(instruction(RETURN, 0, 0, ERRNO | EPERM));
    }
    // An old-ABI number: refused (greater than or equal to its base).
    program.push(instruction(JUMP_AT_LEAST, 0, 1, OLD_ABI_BASE));
    program.push(instruction(RETURN, 0, 0, ERRNO | EPERM));
    program.push(instruction(RETURN, 0, 0, ALLOW));
    program
}

#[cfg(test)]
#[allow(clippy::panic, clippy::indexing_slicing, clippy::arithmetic_side_effects, reason = "a test")]
mod tests {
    use super::number::*;
    use super::*;

    /// A classic BPF interpreter of the instructions the filter uses, over
    /// `struct seccomp_data` as words: what the kernel would return.
    fn run(program: &BpfProgram, architecture: u32, call: u32, first_argument: u32) -> u32 {
        let word = |at: u32| match at {
            NUMBER_AT => call,
            ARCHITECTURE_AT => architecture,
            FIRST_ARGUMENT_AT => first_argument,
            other => panic!("the filter reads no word at {other}"),
        };
        let (mut accumulator, mut at) = (0_u32, 0_usize);
        loop {
            let step = &program[at];
            at += 1;
            match step.code {
                LOAD_WORD => accumulator = word(step.k),
                JUMP_EQUAL => at += usize::from(if accumulator == step.k { step.jt } else { step.jf }),
                JUMP_ANY_BIT => at += usize::from(if accumulator & step.k != 0 { step.jt } else { step.jf }),
                JUMP_AT_LEAST => at += usize::from(if accumulator >= step.k { step.jt } else { step.jf }),
                RETURN => return step.k,
                other => panic!("an instruction the filter does not use: {other:#x}"),
            }
        }
    }

    /// TODO-7861 item 2: on 32-bit Arm the filter holds the other
    /// architectures' rules: programs, tracing and process writes refused;
    /// clone only for a thread; clone3 "not implemented"; without the
    /// network no socket; old-ABI numbers refused; another architecture's
    /// call ends the process; everything else allowed.
    #[test]
    fn the_arm_filter_refuses_what_the_other_architectures_refuse() {
        let offline = filter(false);
        let online = filter(true);
        let refused = ERRNO | EPERM;
        for call in [EXECVE, EXECVEAT, PTRACE, PROCESS_VM_WRITEV, FORK, VFORK] {
            assert_eq!(run(&offline, AUDIT_ARCH_ARM, call, 0), refused, "{call}");
            assert_eq!(run(&online, AUDIT_ARCH_ARM, call, 0), refused, "{call} with the network");
        }
        for call in [SOCKET, CONNECT, BIND, LISTEN, ACCEPT4] {
            assert_eq!(run(&offline, AUDIT_ARCH_ARM, call, 0), refused, "{call} without the network");
            assert_eq!(run(&online, AUDIT_ARCH_ARM, call, 0), ALLOW, "{call} with the network");
        }
        assert_eq!(run(&offline, AUDIT_ARCH_ARM, CLONE, 0x11), refused, "a process");
        assert_eq!(run(&offline, AUDIT_ARCH_ARM, CLONE, CLONE_THREAD | 0x11), ALLOW, "a thread");
        assert_eq!(run(&offline, AUDIT_ARCH_ARM, CLONE3, 0), ERRNO | ENOSYS);
        assert_eq!(run(&offline, AUDIT_ARCH_ARM, OLD_ABI_BASE + EXECVE, 0), refused, "an old-ABI number");
        // read, write and the Arm private calls (0x0f0005, set_tls) stay.
        for call in [3, 4, 0x000f_0005] {
            assert_eq!(run(&offline, AUDIT_ARCH_ARM, call, 0), ALLOW, "{call}");
        }
        assert_eq!(run(&offline, 0x4000_003e, 3, 0), KILL_PROCESS, "another architecture");
    }
}
