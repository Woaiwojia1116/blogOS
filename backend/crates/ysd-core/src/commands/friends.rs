use ysd_error::Result;
use ysd_types::CommandOutput;

use crate::shell::ShellContext;
use super::html_escape_minimal;

pub fn cmd_friends(_args: &[&str], ctx: &mut ShellContext) -> Result<CommandOutput> {
    let slug_dir = "/home/friends";
    let entries = match ctx.vfs().list_dir(&slug_dir.to_string()) {
        Ok(e) => e,
        Err(_) => return Ok(CommandOutput::text("(no friends yet)")),
    };

    let slugs: Vec<String> = entries
        .iter()
        .filter(|e| e.kind.is_dir())
        .map(|e| e.name.clone())
        .collect();

    if slugs.is_empty() {
        return Ok(CommandOutput::text("(no friends yet)"));
    }

    let mut cards: Vec<String> = Vec::new();
    let mut has_html = false;

    for slug in &slugs {
        let card_path = format!("{}/{}/card.md", slug_dir, slug);
        let bytes = match ctx.vfs().read(&card_path) {
            Ok(b) => b,
            Err(_) => continue,
        };
        let view = match ctx.resources().decode(&bytes, &card_path, None) {
            Ok(v) => v,
            Err(_) => continue,
        };

        match view.html {
            Some(html) => {
                has_html = true;
                cards.push(html);
            }
            None => {
                cards.push(format!(
                    r#"<div class="friend-card friend-card-text"><pre class="friend-card-summary">{}</pre></div>"#,
                    html_escape_minimal(&view.summary)
                ));
            }
        }
    }

    if cards.is_empty() {
        return Ok(CommandOutput::text("(no friend cards found)"));
    }

    let joined = if has_html {
        cards.join(r#"<div class="friend-card-sep"></div>"#)
    } else {
        cards.join("\n")
    };

    Ok(CommandOutput::html(joined))
}
