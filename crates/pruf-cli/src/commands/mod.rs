//! CLI commands

pub mod bench;
pub mod check;
pub mod ci;
pub mod compare;
pub mod doctor;
pub mod improve;
pub mod init;
pub mod install;
pub mod leaderboard;
pub mod login;
pub mod logout;
pub mod mcp;
pub mod publish;
pub mod registry;
pub mod results;
pub mod search;
pub mod submit;
pub mod trace;
pub mod update;
pub mod why_not;

/// Warn (once) that an agent adapter can't see skill invocations.
pub fn warn_if_experimental(agent: pruf_harness::HarnessType) {
    use std::sync::atomic::{AtomicBool, Ordering};
    static WARNED: AtomicBool = AtomicBool::new(false);
    if !agent.measures_invocation() && !WARNED.swap(true, Ordering::Relaxed) {
        anstream::eprintln!(
            "\x1b[33mnote:\x1b[0m {agent} support is experimental: pruf can see that it answered, \
             not whether it used the skill. Use --agent claude for a real trigger check."
        );
    }
}
