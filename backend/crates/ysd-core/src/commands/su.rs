use ysd_error::Result;
use ysd_types::CommandOutput;

use crate::shell::ShellContext;

pub fn cmd_su(args: &[&str], _ctx: &mut ShellContext) -> Result<CommandOutput> {
    match args.first().copied() {
        None => Ok(CommandOutput::text(
            "\n  su: you're already ysd.\n  There's no one else here. 🌸\n",
        )),
        Some("root") => Ok(CommandOutput::text(
            "\n  su: Authentication failure\n  Maybe try asking the root bee? 🐝\n",
        )),
        Some(name) => Ok(CommandOutput::text(format!(
            "\n  su: user '{name}' does not exist\n  Maybe they'll join us someday. 🌸\n",
        ))),
    }
}
