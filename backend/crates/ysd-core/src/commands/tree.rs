use ysd_error::Result;
use ysd_types::CommandOutput;

use crate::shell::ShellContext;
use crate::vfs::VFS;

pub fn cmd_tree(args: &[&str], ctx: &mut ShellContext) -> Result<CommandOutput> {
    let path = if let Some(p) = args.first() {
        let resolved = ctx.vfs().resolve(&ctx.cwd(), p)?;
        resolved.absolute
    } else {
        ctx.cwd().to_string()
    };
    let mut output = Vec::new();
    tree_recursive(ctx.vfs(), &path, &mut output, "")?;
    Ok(CommandOutput::text(output.join("\n")))
}

fn tree_recursive(
    vfs: &VFS,
    path: &str,
    output: &mut Vec<String>,
    prefix: &str,
) -> Result<()> {
    let entries = vfs.list_dir(&path.to_string())?;
    let count = entries.len();
    for (i, entry) in entries.iter().enumerate() {
        let is_last_entry = i == count - 1;
        let connector = if is_last_entry { "└── " } else { "├── " };
        let name = if entry.kind.is_dir() {
            format!("{}/", entry.name)
        } else {
            entry.name.clone()
        };
        output.push(format!("{}{}{}", prefix, connector, name));

        if entry.kind.is_dir() {
            let child_prefix = if is_last_entry {
                format!("{}    ", prefix)
            } else {
                format!("{}│   ", prefix)
            };
            let child_path = if path == "/" {
                format!("/{}", entry.name)
            } else {
                format!("{}/{}", path, entry.name)
            };
            tree_recursive(vfs, &child_path, output, &child_prefix)?;
        }
    }
    Ok(())
}
