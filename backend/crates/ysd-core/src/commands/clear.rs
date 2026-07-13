use ysd_error::Result;
use ysd_types::CommandOutput;

use crate::shell::ShellContext;

pub fn cmd_clear(_args: &[&str], _ctx: &mut ShellContext) -> Result<CommandOutput> {
    Ok(CommandOutput::Clear)
}
