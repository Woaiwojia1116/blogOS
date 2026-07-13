use ysd_error::{BlogError, Result};
use ysd_types::CommandOutput;

use crate::shell::ShellContext;

pub fn cmd_fastfetch(_args: &[&str], ctx: &mut ShellContext) -> Result<CommandOutput> {
    let bytes = ctx.vfs().read(&"/etc/os.json".to_string())?;
    let json: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| {
        BlogError::ParseError { path: "/etc/os.json".into(), detail: e.to_string() }
    })?;

    let os      = json.get("os").and_then(|v| v.as_str()).unwrap_or("Unknown");
    let kernel  = json.get("kernel").and_then(|v| v.as_str()).unwrap_or("?");
    let focus   = json.get("focus").and_then(|v| v.as_str()).unwrap_or("");
    let uptime  = json.get("uptime_days").and_then(|v| v.as_u64()).unwrap_or(0);
    let proj    = json.get("projects_count").and_then(|v| v.as_u64()).unwrap_or(0);

    let info_lines: Vec<String> = vec![
        format!("  ysd@{os}"),
        format!("  OS:       {os}"),
        format!("  Kernel:   {kernel}"),
        format!("  Uptime:   {uptime} days"),
        format!("  Focus:    {focus}"),
        format!("  Projects: {proj}"),
    ];

    let ascii_lines = ["        🌸", "       /\\", "      /  \\", "     /    \\", "    /______\\"];

    let mut out = String::new();
    for (i, ascii_line) in ascii_lines.iter().enumerate() {
        out.push_str(ascii_line);
        if i > 0 && i - 1 < info_lines.len() {
            out.push_str(&info_lines[i - 1]);
        }
        out.push('\n');
    }
    Ok(CommandOutput::text(out.trim().to_string()))
}
