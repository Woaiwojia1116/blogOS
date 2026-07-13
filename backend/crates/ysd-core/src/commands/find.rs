use ysd_error::{BlogError, Result};
use ysd_types::CommandOutput;

use crate::shell::ShellContext;
use crate::vfs::VFS;

pub fn cmd_find(args: &[&str], ctx: &mut ShellContext) -> Result<CommandOutput> {
    let pattern = args.first().ok_or(BlogError::MissingArgument { cmd: "find".into(), arg: "pattern".into() })?;
    let start_path = if args.len() > 1 {
        let resolved = ctx.vfs().resolve(&ctx.cwd(), args[1])?;
        resolved.absolute
    } else {
        ctx.cwd().to_string()
    };
    let mut matches = Vec::new();
    find_recursive(ctx.vfs(), &start_path, pattern, &mut matches)?;
    if matches.is_empty() {
        Ok(CommandOutput::text("(no results)"))
    } else {
        Ok(CommandOutput::text(matches.join("\n")))
    }
}

fn find_recursive(vfs: &VFS, path: &str, pattern: &str, matches: &mut Vec<String>) -> Result<()> {
    let entries = vfs.list_dir(&path.to_string())?;
    for entry in entries {
        if entry.name.to_lowercase().contains(&pattern.to_lowercase()) {
            matches.push(entry.path.clone());
        }
        if entry.kind.is_dir() {
            find_recursive(vfs, &entry.path, pattern, matches)?;
        }
    }
    Ok(())
}
