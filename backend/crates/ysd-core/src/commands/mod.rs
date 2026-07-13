//! # ysd-core / commands
//!
//! 内置命令集——每个命令一个文件，通过 `register_defaults` 统一注册。
//! 外部 crate 可通过 `Shell::new_empty()` + `register()` 选择性引入。

mod ls;
mod cd;
mod pwd;
mod cat;
mod clear;
mod help;
mod exit;
mod tree;
mod find;
mod visit;
mod friends;
mod fastfetch;
mod git;
mod sudo;
mod su;

use crate::shell::CommandRegistry;

pub(crate) fn html_escape_minimal(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#x27;")
}

pub fn register_defaults(registry: &mut CommandRegistry) {
    registry.register("ls", ls::cmd_ls);
    registry.register("cd", cd::cmd_cd);
    registry.register("pwd", pwd::cmd_pwd);
    registry.register("cat", cat::cmd_cat);
    registry.register("clear", clear::cmd_clear);
    registry.register("help", help::cmd_help);
    registry.register("exit", exit::cmd_exit);
    registry.register("tree", tree::cmd_tree);
    registry.register("find", find::cmd_find);
    registry.register("visit", visit::cmd_visit);
    registry.register("friends", friends::cmd_friends);
    registry.register("fastfetch", fastfetch::cmd_fastfetch);
    registry.register("git", git::cmd_git);
    registry.register("sudo", sudo::cmd_sudo);
    registry.register("su", su::cmd_su);
}
