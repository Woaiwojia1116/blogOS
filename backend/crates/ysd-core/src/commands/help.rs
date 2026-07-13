use ysd_error::Result;
use ysd_types::CommandOutput;

use crate::shell::ShellContext;

pub fn cmd_help(_args: &[&str], _ctx: &mut ShellContext) -> Result<CommandOutput> {
    let text = r#"Available commands:
  ls [path]     List directory contents
  cd <path>     Change directory
  pwd           Print working directory
  cat <file>    Display file contents
  tree [path]   Recursively list directory tree
  find <name>   Find files matching name pattern
  friends       Show all friend cards
  visit <slug>  Visit a friend site (opens external URL)
  fastfetch     Display system information
  git log       Show learning history
  clear         Clear screen
  help          Show this help message
  exit          Exit the shell

Friends:
  friends                  show all friend cards (with avatars)
  cat /home/friends/<slug>/card.md   view a single friend card
  visit <slug>             open friend's site in new tab
"#;
    Ok(CommandOutput::text(text))
}
