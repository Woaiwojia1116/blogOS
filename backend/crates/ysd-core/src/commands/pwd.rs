use ysd_error::Result;
use ysd_types::CommandOutput;

use crate::shell::ShellContext;

pub fn cmd_pwd(_args: &[&str], ctx: &mut ShellContext) -> Result<CommandOutput> {
    Ok(CommandOutput::text(ctx.cwd().to_string()))
}
