use ysd_error::Result;
use ysd_types::CommandOutput;

use crate::shell::ShellContext;

pub fn cmd_sudo(args: &[&str], _ctx: &mut ShellContext) -> Result<CommandOutput> {
    match args.first().copied() {
        Some("love") => Ok(CommandOutput::text(
            "\n  Permission denied.\n  Need coffee first ☕\n",
        )),
        Some("rm") if args.get(1) == Some(&"-rf") => Ok(CommandOutput::text(
            "\n  Nice try.\n  But we don't do that here.\n",
        )),
        Some(cmd) => Ok(CommandOutput::text(format!(
            "\n  sudo: '{cmd}': command not found\n  You're not root. You never will be. 🌸\n",
        ))),
        None => Ok(CommandOutput::text(
            "\n  sudo: no command given\n  Try 'sudo love'. See what happens.\n",
        )),
    }
}
