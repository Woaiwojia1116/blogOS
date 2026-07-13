use ysd_error::Result;
use ysd_types::CommandOutput;

use crate::shell::ShellContext;
use crate::vfs::VFS;
use ysd_resource::ResourceRegistry;

pub fn cmd_git(args: &[&str], ctx: &mut ShellContext) -> Result<CommandOutput> {
    let sub = args.first().copied().unwrap_or("log");
    if sub == "log" {
        let mut entries = Vec::new();
        collect_articles(ctx.vfs(), ctx.resources(), "/home/ysd", &mut entries)?;
        entries.sort();
        let mut out = String::from("commit learning-history\nAuthor: ysd <ysd@example.com>\n\n");
        for (date, title, path) in entries {
            out.push_str(&format!("  [{date}] {title} ({path})\n"));
        }
        Ok(CommandOutput::text(out))
    } else {
        Ok(CommandOutput::text(format!("git: '{sub}' is not a git-command. Try 'git log'.")))
    }
}

fn collect_articles(vfs: &VFS, resources: &ResourceRegistry, path: &str, out: &mut Vec<(String, String, String)>) -> Result<()> {
    if path == "/etc" || path == "/home/friends" { return Ok(()); }
    let entries = match vfs.list_dir(&path.to_string()) {
        Ok(e) => e,
        Err(_) => return Ok(()),
    };
    for entry in entries {
        if entry.kind.is_dir() {
            collect_articles(vfs, resources, &entry.path, out)?;
        } else if entry.name.ends_with(".md") {
            if let Ok(bytes) = vfs.read(&entry.path) {
                if let Ok(view) = resources.decode(&bytes, &entry.path, None) {
                    let title = view.meta.get("title").and_then(|v| v.as_str())
                        .unwrap_or(&entry.name).to_string();
                    let date  = view.meta.get("date").and_then(|v| v.as_str())
                        .unwrap_or("").to_string();
                    out.push((date, title, entry.path));
                }
            }
        }
    }
    Ok(())
}
