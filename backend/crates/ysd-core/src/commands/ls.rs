use ysd_error::Result;
use ysd_types::CommandOutput;

use crate::shell::ShellContext;

pub fn cmd_ls(args: &[&str], ctx: &mut ShellContext) -> Result<CommandOutput> {
    let path = if let Some(p) = args.first() {
        let resolved = ctx.vfs().resolve(&ctx.cwd(), p)?;
        resolved.absolute
    } else {
        ctx.cwd().to_string()
    };
    let entries = ctx.vfs().list_dir(&path)?;
    if entries.is_empty() { return Ok(CommandOutput::text("(empty)")); }
    Ok(CommandOutput::text(entries.iter().map(|e| {
        if e.kind.is_dir() {
            format!("{}/", e.name)
        } else {
            e.name.clone()
        }
    }).collect::<Vec<_>>().join("\n")))
}
