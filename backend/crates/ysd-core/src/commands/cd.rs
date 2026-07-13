use ysd_error::Result;
use ysd_types::CommandOutput;

use crate::event::Event;
use crate::shell::ShellContext;

pub fn cmd_cd(args: &[&str], ctx: &mut ShellContext) -> Result<CommandOutput> {
    let target = args.first().unwrap_or(&"/");
    let resolved = ctx.vfs().resolve(&ctx.cwd(), target)?;
    ctx.vfs().list_dir(&resolved.absolute)?;
    let from = ctx.cwd().to_string();
    ctx.set_cwd(resolved.absolute.clone());
    ctx.publish_event(Event::CwdChanged { from, to: resolved.absolute.clone() })?;
    Ok(CommandOutput::text(resolved.absolute))
}
