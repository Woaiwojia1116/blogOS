use ysd_error::{BlogError, Result};
use ysd_types::CommandOutput;

use crate::shell::ShellContext;

pub fn cmd_cat(args: &[&str], ctx: &mut ShellContext) -> Result<CommandOutput> {
    let path = args.first().ok_or(BlogError::MissingArgument { cmd: "cat".into(), arg: "path".into() })?;
    let resolved = ctx.vfs().resolve(&ctx.cwd(), path)?;
    let bytes = ctx.vfs().read(&resolved.absolute)?;
    let view = ctx.resources().decode(&bytes, &resolved.absolute, None)?;

    match view.html {
        Some(html) => Ok(CommandOutput::html(html)),
        None => Ok(CommandOutput::text(view.summary)),
    }
}
