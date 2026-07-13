//! # ysd-core / shell
//!
//! Shell 引擎：命令解析 + 分发。
//!
//! - `ShellContext`：带 `RefCell<VPath>` 的 cwd 内部可变性
//! - `CommandRegistry`：命令 name → handler 函数指针映射
//! - `Shell`：持有 VFS + ResourceRegistry + EventBus + CommandRegistry

use std::cell::RefCell;
use std::collections::HashMap;

use ysd_error::{BlogError, Result};
use ysd_resource::ResourceRegistry;
use ysd_types::{CommandOutput, VPath};

use crate::event::{Event, EventBus};
use crate::vfs::VFS;

/// 命令 handler 函数类型。
pub type CommandHandler = fn(args: &[&str], ctx: &mut ShellContext) -> Result<CommandOutput>;

/// Shell 执行上下文 — 通过 `&ShellContext` 让 handler 可修改 cwd。
pub struct ShellContext {
    vfs:       VFS,
    resources: ResourceRegistry,
    cwd:       RefCell<VPath>,
    bus:       Box<dyn EventBus>,
}

impl ShellContext {
    pub fn new(vfs: VFS, resources: ResourceRegistry, bus: Box<dyn EventBus>, home: VPath) -> Self {
        Self { vfs, resources, cwd: RefCell::new(home), bus }
    }

    pub fn vfs(&self) -> &VFS { &self.vfs }
    pub fn resources(&self) -> &ResourceRegistry { &self.resources }
    pub fn cwd(&self) -> std::cell::Ref<'_, VPath> { self.cwd.borrow() }

    /// 修改 cwd（cd 命令用）—— 内部可变性通过 RefCell 实现
    pub fn set_cwd(&self, path: VPath) {
        self.cwd.replace(path);
    }

    pub fn publish_event(&self, event: Event) -> Result<()> {
        self.bus.publish(event)
    }
}

/// 命令注册表。
pub struct CommandRegistry {
    handlers: HashMap<&'static str, CommandHandler>,
}

impl CommandRegistry {
    pub fn new() -> Self { Self { handlers: HashMap::new() } }

    pub fn register(&mut self, name: &'static str, h: CommandHandler) {
        self.handlers.insert(name, h);
    }

    pub fn dispatch(&self, cmd: &str, args: &[&str], ctx: &mut ShellContext) -> Result<CommandOutput> {
        let handler = self.handlers.get(cmd).ok_or_else(|| BlogError::unknown_command(cmd))?;
        handler(args, ctx)
    }
}

impl Default for CommandRegistry {
    fn default() -> Self { Self::new() }
}

/// Shell 引擎。
pub struct Shell {
    ctx:      ShellContext,
    commands: CommandRegistry,
}

impl Shell {
    /// 构造带全部默认命令的 Shell。
    pub fn new(vfs: VFS, resources: ResourceRegistry, bus: Box<dyn EventBus>, home: VPath) -> Self {
        let mut shell = Self {
            ctx:      ShellContext::new(vfs, resources, bus, home),
            commands: CommandRegistry::new(),
        };
        shell.register_defaults();
        shell.ctx.publish_event(Event::ShellInit { version: "0.1.0".into() }).ok();
        shell
    }

    /// 构造空 Shell（不注册任何命令），供外部 crate 自定义命令集。
    ///
    /// 典型用法：
    /// ```ignore
    /// let mut shell = Shell::new_empty(vfs, resources, bus, home);
    /// shell.register("ls", my_ls);
    /// shell.register("cat", my_cat);
    /// ```
    pub fn new_empty(vfs: VFS, resources: ResourceRegistry, bus: Box<dyn EventBus>, home: VPath) -> Self {
        let shell = Self {
            ctx:      ShellContext::new(vfs, resources, bus, home),
            commands: CommandRegistry::new(),
        };
        shell.ctx.publish_event(Event::ShellInit { version: "0.1.0".into() }).ok();
        shell
    }

    /// 注册单个命令——供外部 crate 自定义命令集使用。
    pub fn register(&mut self, name: &'static str, handler: CommandHandler) {
        self.commands.register(name, handler);
    }

    pub fn ctx(&self) -> &ShellContext { &self.ctx }
    pub fn commands(&self) -> &CommandRegistry { &self.commands }

    fn register_defaults(&mut self) {
        self.commands.register("ls", cmd_ls);
        self.commands.register("cd", cmd_cd);
        self.commands.register("pwd", cmd_pwd);
        self.commands.register("cat", cmd_cat);
        self.commands.register("clear", cmd_clear);
        self.commands.register("help", cmd_help);
        self.commands.register("exit", cmd_exit);
        // Phase 2
        self.commands.register("tree", cmd_tree);
        self.commands.register("find", cmd_find);
        self.commands.register("visit", cmd_visit);
        // Phase 2.5 彩蛋
        self.commands.register("fastfetch", cmd_fastfetch);
        self.commands.register("git", cmd_git);
        self.commands.register("sudo", cmd_sudo);
        self.commands.register("su", cmd_su);
    }

    /// 解析输入并执行命令。
    pub fn run_command(&mut self, input: &str) -> Result<CommandOutput> {
        let trimmed = input.trim();
        if trimmed.is_empty() { return Ok(CommandOutput::Text(String::new())); }
        let mut parts = trimmed.split_whitespace();
        let cmd = parts.next().unwrap();
        let args: Vec<&str> = parts.collect();

        let args_owned: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        self.ctx.publish_event(Event::CommandRun {
            cmd: cmd.into(),
            args: args_owned,
        })?;

        let commands = &self.commands;
        match commands.dispatch(cmd, &args, &mut self.ctx) {
            Ok(output) => Ok(output),
            Err(BlogError::UnknownCommand { .. }) => {
                Ok(CommandOutput::text(format!("{cmd}: command not found. Type 'help' for available commands.")))
            }
            Err(e)  => Err(e),
        }
    }
}

// ════════════════════════════════════════════════════════════
// 内置命令
// ════════════════════════════════════════════════════════════

fn cmd_ls(args: &[&str], ctx: &mut ShellContext) -> Result<CommandOutput> {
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

fn cmd_cd(args: &[&str], ctx: &mut ShellContext) -> Result<CommandOutput> {
    let target = args.first().unwrap_or(&"/");
    let resolved = ctx.vfs().resolve(&ctx.cwd(), target)?;
    ctx.vfs().list_dir(&resolved.absolute)?;
    let from = ctx.cwd().to_string();
    ctx.set_cwd(resolved.absolute.clone());
    ctx.publish_event(Event::CwdChanged { from, to: resolved.absolute.clone() })?;
    Ok(CommandOutput::text(resolved.absolute))
}

fn cmd_pwd(_args: &[&str], ctx: &mut ShellContext) -> Result<CommandOutput> {
    Ok(CommandOutput::text(ctx.cwd().to_string()))
}

fn cmd_cat(args: &[&str], ctx: &mut ShellContext) -> Result<CommandOutput> {
    let path = args.first().ok_or(BlogError::MissingArgument { cmd: "cat".into(), arg: "path".into() })?;
    let resolved = ctx.vfs().resolve(&ctx.cwd(), path)?;
    let bytes = ctx.vfs().read(&resolved.absolute)?;
    let view = ctx.resources().decode(&bytes, &resolved.absolute, None)?;
    Ok(CommandOutput::text(view.summary))
}

fn cmd_clear(_args: &[&str], _ctx: &mut ShellContext) -> Result<CommandOutput> {
    Ok(CommandOutput::Clear)
}

fn cmd_help(_args: &[&str], _ctx: &mut ShellContext) -> Result<CommandOutput> {
    let text = r#"Available commands:
  ls [path]     List directory contents
  cd <path>     Change directory
  pwd           Print working directory
  cat <file>    Display file contents
  tree [path]   Recursively list directory tree
  find <name>   Find files matching name pattern
  visit <slug>  Visit a friend site (opens external URL)
  fastfetch     Display system information
  git log       Show learning history
  clear         Clear screen
  help          Show this help message
  exit          Exit the shell

Friends:
  tree /home/friends       list all friend cards
  cat  /home/friends/<slug>/card.md   view a friend card
  visit <slug>             open friend's site in new tab

  (tree /home or tree /    shows friends alongside your home)
"#;
    Ok(CommandOutput::text(text))
}

// ════════════════════════════════════════════════════════════
// Phase 2 命令
// ════════════════════════════════════════════════════════════

/// tree — 递归列目录。
///
/// 对每个目录穿透到 Storage::list_dir 重新拉取，不缓存。
/// 输出 Linux tree 风格：每行一条，用 │ └ ─ 连接。
fn cmd_tree(args: &[&str], ctx: &mut ShellContext) -> Result<CommandOutput> {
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

/// find — 文件名搜索（大小写不敏感子串匹配）。
///
/// 当前实现：仅匹配文件名，不搜索内容。
/// 模式为子串包含，精确匹配留未来扩展。
fn cmd_find(args: &[&str], ctx: &mut ShellContext) -> Result<CommandOutput> {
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

/// visit — 友链跳转。
///
/// 1. 解析 slug → 读 /etc/friends.yaml 中对应条目
/// 2. 解析 card.md 取 url 字段
/// 3. 派发 Event::OpenExternal { url }
/// 4. 返回友好提示（实际 window.open 由前端处理）
///
/// 当前简化版：从 /home/friends/<slug>/card.md 推断 URL（跳过 etc/friends.yaml 解析），
/// 未来 Phase 3 加 etc 索引层。
fn cmd_visit(args: &[&str], ctx: &mut ShellContext) -> Result<CommandOutput> {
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

/// fastfetch — 系统信息展示（neofetch 的精神续作）。
///
/// 读 /etc/os.json 实时渲染，比 neofetch 更轻量。
fn cmd_fastfetch(_args: &[&str], ctx: &mut ShellContext) -> Result<CommandOutput> {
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

/// git — 学习历程（不是真正的 git，是彩蛋）。
fn cmd_git(args: &[&str], ctx: &mut ShellContext) -> Result<CommandOutput> {
    let sub = args.first().copied().unwrap_or("log");
    if sub == "log" {
        // 列 /home/ysd 教学目录作为"学习历程"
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

/// 递归收集 .md 文章，提取 (date, title, path)。
///
/// 通过 `ResourceRegistry::decode` 走统一的 frontmatter 解析管线，
/// 避免 shell 层自实现 YAML 提取（职责分离铁律）。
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
                // ResourceRegistry::decode 已处理 UTF-8 校验 + frontmatter 解析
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

/// sudo — 彩蛋（永远Permission denied）。
fn cmd_sudo(args: &[&str], _ctx: &mut ShellContext) -> Result<CommandOutput> {
    match args.first().copied() {
        Some("love") => Ok(CommandOutput::text(
            "\n  Permission denied.\n  Need coffee first ☕\n",
        )),
        Some("rm") if args.get(1) == Some(&"-rf") => Ok(CommandOutput::text(
            "\n  Nice try.\n  But we don't do that here.\n",
        )),
        Some(cmd) => Ok(CommandOutput::text(format!(
            "\n  sudo: '{cmd}': command not found\n  You're not root. You never will be. 🌸\n",
        ))),
        None => Ok(CommandOutput::text(
            "\n  sudo: no command given\n  Try 'sudo love'. See what happens.\n",
        )),
    }
}

/// su —— 彩蛋（切换用户？这里只有 ysd 一个用户）。
fn cmd_su(args: &[&str], _ctx: &mut ShellContext) -> Result<CommandOutput> {
    match args.first().copied() {
        None => Ok(CommandOutput::text(
            "\n  su: you're already ysd.\n  There's no one else here. 🌸\n",
        )),
        Some("root") => Ok(CommandOutput::text(
            "\n  su: Authentication failure\n  Maybe try asking the root bee? 🐝\n",
        )),
        Some(name) => Ok(CommandOutput::text(format!(
            "\n  su: user '{name}' does not exist\n  Maybe they'll join us someday. 🌸\n",
        ))),
    }
}

fn cmd_exit(_args: &[&str], _ctx: &mut ShellContext) -> Result<CommandOutput> {
    Ok(CommandOutput::Exit)
}

// ════════════════════════════════════════════════════════════
// 单元测试
// ════════════════════════════════════════════════════════════

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::LocalEventBus;

    fn setup_shell() -> Shell {
        use std::collections::HashMap;
        use ysd_storage::{infer_mime, MemoryStorage};

        let mut files = HashMap::new();
        let mut dirs  = HashMap::new();
        let mut metas = HashMap::new();

        files.insert("/home/ysd/a.md".to_string(), b"hello".to_vec());
        dirs.insert("/".to_string(), vec!["home".to_string()]);
        dirs.insert("/home".to_string(), vec!["ysd".to_string()]);
        dirs.insert("/home/ysd".to_string(), vec!["a.md".to_string(), "docs".to_string()]);
        dirs.insert("/home/ysd/docs".to_string(), vec![]);
        metas.insert("/".to_string(),          ysd_types::EntryMeta { size: 0, modified: None, mime: None });
        metas.insert("/home".to_string(),      ysd_types::EntryMeta { size: 0, modified: None, mime: None });
        metas.insert("/home/ysd".to_string(),  ysd_types::EntryMeta { size: 0, modified: None, mime: None });
        metas.insert("/home/ysd/a.md".to_string(), ysd_types::EntryMeta { size: 5, modified: None, mime: infer_mime("a.md") });
        metas.insert("/home/ysd/docs".to_string(), ysd_types::EntryMeta { size: 0, modified: None, mime: None });

        let storage = MemoryStorage::from_maps(files, dirs, metas);
        let vfs = VFS::new(Box::new(storage));
        let resources = ResourceRegistry::new();
        let bus = Box::new(LocalEventBus::new());
        Shell::new(vfs, resources, bus, "/home/ysd".into())
    }

    #[test]
    fn ls_lists_current_dir() {
        let mut shell = setup_shell();
        let out = shell.run_command("ls").unwrap();
        let text = out.into_text();
        assert!(text.contains("a.md"));
        assert!(text.contains("docs/"));
    }

    #[test]
    fn cd_changes_cwd() {
        let mut shell = setup_shell();
        shell.run_command("cd /home").unwrap();
        let out = shell.run_command("pwd").unwrap();
        assert_eq!(out, CommandOutput::text("/home"));
    }

    #[test]
    fn cd_into_file_returns_not_a_directory() {
        let mut shell = setup_shell();
        let e = shell.run_command("cd a.md").unwrap_err();
        assert_eq!(e, BlogError::NotADirectory { path: "/home/ysd/a.md".into() });
    }

    #[test]
    fn pwd_prints_cwd() {
        let mut shell = setup_shell();
        let out = shell.run_command("pwd").unwrap();
        assert_eq!(out, CommandOutput::text("/home/ysd"));
    }

    #[test]
    fn cat_reads_file_content() {
        let mut shell = setup_shell();
        let out = shell.run_command("cat a.md").unwrap();
        assert_eq!(out, CommandOutput::text("hello"));
    }

    #[test]
    fn unknown_command_returns_friendly_message() {
        let mut shell = setup_shell();
        let out = shell.run_command("foobar").unwrap();
        let text = out.into_text();
        assert!(text.contains("command not found"));
    }

    #[test]
    fn help_lists_commands() {
        let mut shell = setup_shell();
        let out = shell.run_command("help").unwrap();
        let text = out.into_text();
        assert!(text.contains("ls"));
        assert!(text.contains("cd"));
        assert!(text.contains("cat"));
        assert!(text.contains("exit"));
    }

    #[test]
    fn clear_returns_clear_variant() {
        let mut shell = setup_shell();
        let out = shell.run_command("clear").unwrap();
        assert_eq!(out, CommandOutput::Clear);
    }

    #[test]
    fn exit_returns_exit_variant() {
        let mut shell = setup_shell();
        let out = shell.run_command("exit").unwrap();
        assert_eq!(out, CommandOutput::Exit);
    }

    #[test]
    fn new_empty_has_no_commands() {
        use std::collections::HashMap;
        use ysd_storage::MemoryStorage;

        let mut dirs  = HashMap::new();
        let mut metas = HashMap::new();
        dirs.insert("/".to_string(), vec!["home".to_string()]);
        dirs.insert("/home".to_string(), vec!["ysd".to_string()]);
        dirs.insert("/home/ysd".to_string(), vec![]);
        metas.insert("/".to_string(), ysd_types::EntryMeta { size: 0, modified: None, mime: None });
        metas.insert("/home".to_string(), ysd_types::EntryMeta { size: 0, modified: None, mime: None });
        metas.insert("/home/ysd".to_string(), ysd_types::EntryMeta { size: 0, modified: None, mime: None });

        let storage = MemoryStorage::from_maps(HashMap::new(), dirs, metas);
        let vfs = VFS::new(Box::new(storage));
        let resources = ResourceRegistry::new();
        let bus = Box::new(LocalEventBus::new());
        let mut shell = Shell::new_empty(vfs, resources, bus, "/home/ysd".into());

        let out = shell.run_command("ls").unwrap();
        let text = out.into_text();
        assert!(text.contains("command not found"), "empty shell should report unknown command; got: {text}");
    }

    #[test]
    fn register_adds_custom_command() {
        use std::collections::HashMap;
        use ysd_storage::MemoryStorage;

        let mut dirs  = HashMap::new();
        let mut metas = HashMap::new();
        dirs.insert("/".to_string(), vec!["home".to_string()]);
        dirs.insert("/home".to_string(), vec!["ysd".to_string()]);
        dirs.insert("/home/ysd".to_string(), vec![]);
        metas.insert("/".to_string(), ysd_types::EntryMeta { size: 0, modified: None, mime: None });
        metas.insert("/home".to_string(), ysd_types::EntryMeta { size: 0, modified: None, mime: None });
        metas.insert("/home/ysd".to_string(), ysd_types::EntryMeta { size: 0, modified: None, mime: None });

        let storage = MemoryStorage::from_maps(HashMap::new(), dirs, metas);
        let vfs = VFS::new(Box::new(storage));
        let resources = ResourceRegistry::new();
        let bus = Box::new(LocalEventBus::new());
        let mut shell = Shell::new_empty(vfs, resources, bus, "/home/ysd".into());

        fn cmd_greet(_args: &[&str], _ctx: &mut ShellContext) -> Result<CommandOutput> {
            Ok(CommandOutput::text("hello from custom command"))
        }
        shell.register("greet", cmd_greet);

        let out = shell.run_command("greet").unwrap();
        assert_eq!(out, CommandOutput::text("hello from custom command"));
    }

    // ──────────────── Phase 2 测试 ────────────────

    #[test]
    fn tree_shows_directory_structure() {
        let mut shell = setup_shell();
        let out = shell.run_command("tree").unwrap();
        let text = out.into_text();
        assert!(text.contains("a.md"));
        assert!(text.contains("docs/"));
        assert!(text.contains("├──") || text.contains("└──"));
    }

    #[test]
    fn tree_with_path_argument() {
        let mut shell = setup_shell();
        let out = shell.run_command("tree /home/ysd").unwrap();
        let text = out.into_text();
        assert!(text.contains("a.md"));
    }

    #[test]
    fn find_matches_filename() {
        let mut shell = setup_shell();
        let out = shell.run_command("find a.md").unwrap();
        let text = out.into_text();
        assert!(text.contains("/home/ysd/a.md"));
    }

    #[test]
    fn find_no_match_returns_no_results() {
        let mut shell = setup_shell();
        let out = shell.run_command("find nonexistent").unwrap();
        let text = out.into_text();
        assert!(text.contains("no results"));
    }

    #[test]
    fn find_case_insensitive() {
        let mut shell = setup_shell();
        let out = shell.run_command("find A.MD").unwrap();
        let text = out.into_text();
        assert!(text.contains("/home/ysd/a.md"));
    }

    #[test]
    fn visit_friend_card_dispatches_open_external() {
        use std::collections::HashMap;
        use ysd_storage::{infer_mime, MemoryStorage};

        let mut files = HashMap::new();
        let mut dirs  = HashMap::new();
        let mut metas = HashMap::new();

        files.insert("/home/friends/alice/card.md".to_string(), b"---\nslug: alice\nname: Alice\nurl: https://alice.example.com\n---\n# Alice\n".to_vec());
        dirs.insert("/".to_string(), vec!["home".to_string()]);
        dirs.insert("/home".to_string(), vec!["friends".to_string()]);
        dirs.insert("/home/friends".to_string(), vec!["alice".to_string()]);
        dirs.insert("/home/friends/alice".to_string(), vec!["card.md".to_string()]);
        metas.insert("/".to_string(), ysd_types::EntryMeta { size: 0, modified: None, mime: None });
        metas.insert("/home".to_string(), ysd_types::EntryMeta { size: 0, modified: None, mime: None });
        metas.insert("/home/friends".to_string(), ysd_types::EntryMeta { size: 0, modified: None, mime: None });
        metas.insert("/home/friends/alice".to_string(), ysd_types::EntryMeta { size: 0, modified: None, mime: None });
        metas.insert("/home/friends/alice/card.md".to_string(), ysd_types::EntryMeta { size: 0, modified: None, mime: infer_mime("card.md") });

        let storage = MemoryStorage::from_maps(files, dirs, metas);
        let vfs = VFS::new(Box::new(storage));
        let resources = ResourceRegistry::new();
        let bus = Box::new(LocalEventBus::new());
        let mut shell = Shell::new(vfs, resources, bus, "/home/ysd".into());

        let out = shell.run_command("visit alice").unwrap();
        let text = out.into_text();
        assert!(text.contains("alice.example.com"));
        assert!(text.contains("Visiting"));
    }

    #[test]
    fn visit_missing_slug_returns_error() {
        let mut shell = setup_shell();
        let e = shell.run_command("visit").unwrap_err();
        match e {
            BlogError::MissingArgument { cmd, .. } => assert_eq!(cmd, "visit"),
            _ => panic!("wrong error"),
        }
    }

    #[test]
    fn visit_nonexistent_friend_returns_not_found() {
        let mut shell = setup_shell();
        let e = shell.run_command("visit nobody").unwrap_err();
        assert_eq!(e, BlogError::not_found("/home/friends/nobody/card.md"));
    }

    // ──────────────── git log 测试 ────────────────

    /// 校验 `cmd_git` 经 ResourceRegistry::decode 端到端抽取 frontmatter：
    /// - 含 frontmatter → 抽取 title / date
    /// - 无 frontmatter → 回退文件名
    /// - 子目录递归 → 命中嵌套文章
    #[test]
    fn git_log_lists_articles_with_frontmatter() {
        use std::collections::HashMap;
        use ysd_storage::{infer_mime, MemoryStorage};

        let mut files = HashMap::new();
        let mut dirs  = HashMap::new();
        let mut metas = HashMap::new();

        files.insert("/home/ysd/a.md".to_string(),
            b"---\ntitle: First Article\ndate: 2026-01-01\n---\n# Body\n".to_vec());
        files.insert("/home/ysd/docs/b.md".to_string(),
            b"---\ntitle: Second Article\ndate: 2026-02-02\n---\n# Body\n".to_vec());
        // 无 frontmatter → 用文件名兜底
        files.insert("/home/ysd/docs/c.md".to_string(),
            b"# Just a heading\n".to_vec());

        dirs.insert("/".to_string(), vec!["home".to_string()]);
        dirs.insert("/home".to_string(), vec!["ysd".to_string()]);
        dirs.insert("/home/ysd".to_string(), vec!["a.md".to_string(), "docs".to_string()]);
        dirs.insert("/home/ysd/docs".to_string(), vec!["b.md".to_string(), "c.md".to_string()]);

        for p in ["/", "/home", "/home/ysd", "/home/ysd/docs",
                  "/home/ysd/a.md", "/home/ysd/docs/b.md", "/home/ysd/docs/c.md"] {
            metas.insert(p.to_string(), ysd_types::EntryMeta { size: 0, modified: None, mime: None });
        }
        metas.insert("/home/ysd/a.md".to_string(),       ysd_types::EntryMeta { size: 0, modified: None, mime: infer_mime("a.md") });
        metas.insert("/home/ysd/docs/b.md".to_string(),  ysd_types::EntryMeta { size: 0, modified: None, mime: infer_mime("b.md") });
        metas.insert("/home/ysd/docs/c.md".to_string(),  ysd_types::EntryMeta { size: 0, modified: None, mime: infer_mime("c.md") });

        let storage = MemoryStorage::from_maps(files, dirs, metas);
        let vfs = VFS::new(Box::new(storage));
        let resources = ResourceRegistry::new();
        let bus = Box::new(LocalEventBus::new());
        let mut shell = Shell::new(vfs, resources, bus, "/home/ysd".into());

        let out = shell.run_command("git log").unwrap();
        let text = out.into_text();
        assert!(text.contains("First Article"), "应展示 frontmatter title; got: {text}");
        assert!(text.contains("Second Article"), "应展示嵌套 title; got: {text}");
        assert!(text.contains("c.md"), "无 frontmatter 应回退文件名; got: {text}");
        assert!(text.contains("2026-01-01"), "应展示 date; got: {text}");
        assert!(text.contains("2026-02-02"), "应展示嵌套 date; got: {text}");
    }
}
