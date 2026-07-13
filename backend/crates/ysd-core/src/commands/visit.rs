use ysd_error::{BlogError, Result};
use ysd_types::CommandOutput;

use crate::event::Event;
use crate::shell::ShellContext;

pub fn cmd_visit(args: &[&str], ctx: &mut ShellContext) -> Result<CommandOutput> {
    let slug = args.first().ok_or(BlogError::MissingArgument { cmd: "visit".into(), arg: "slug".into() })?;
    let card_path = format!("/home/friends/{}/card.md", slug);

    let bytes = ctx.vfs().read(&card_path.clone())?;
    let view = ctx.resources().decode(&bytes, &card_path, None)?;

    let url = match &view.meta.get("url").and_then(|v| v.as_str()) {
        Some(u) => u.to_string(),
        None => return Err(BlogError::ParseError { path: card_path, detail: "url field missing in friend card".into() }),
    };

    let name = view.meta.get("name").and_then(|v| v.as_str()).unwrap_or(slug);

    ctx.publish_event(Event::OpenExternal { url: url.clone() })?;

    Ok(CommandOutput::text(format!("🌸 Visiting {name}\n  → {url}\n  (frontend opens in new tab)")))
}
