//! # ysd-core / shell
//!
//! Shell 引擎：命令解析 + 分发 + 中间件钩子。
//!
//! - `ShellContext`：带 `RefCell<VPath>` 的 cwd 内部可变性
//! - `CommandRegistry`：命令 name → handler 函数指针映射
//! - `CommandMiddleware`：before_command / after_command 钩子
//! - `Shell`：持有 VFS + ResourceRegistry + EventBus + CommandRegistry + Middleware

use std::cell::RefCell;
use std::collections::HashMap;

use ysd_error::{BlogError, Result};
use ysd_resource::ResourceRegistry;
use ysd_types::{CommandOutput, VPath};

use crate::commands;
use crate::event::{Event, EventBus, LocalEventBus};
use crate::vfs::VFS;

/// 命令 handler 函数类型。
pub type CommandHandler = fn(args: &[&str], ctx: &mut ShellContext) -> Result<CommandOutput>;

/// before_command 钩子类型。
///
/// 在命令执行前调用。接收命令名和参数的只读引用。
/// 返回 `Ok(())` 继续执行，返回 `Err(..)` 中止执行并返回错误。
///
/// 使用 `Box<dyn Fn>` 而非 `fn` 指针，允许闭包捕获外部状态（如计数器、日志等）。
pub type BeforeCommandHook = Box<dyn Fn(&str, &[&str], &ShellContext) -> Result<()>>;

/// after_command 钩子类型。
///
/// 在命令执行后调用（无论成功或失败）。
/// `result` 为命令执行结果（可能为 Err）。
///
/// 使用 `Box<dyn Fn>` 而非 `fn` 指针，允许闭包捕获外部状态。
pub type AfterCommandHook = Box<dyn Fn(&str, &[&str], &ShellContext, &Result<CommandOutput>)>;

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

/// 命令中间件——支持 before_command / after_command 钩子。
///
/// 典型用途：权限检查、日志记录、审计追踪、指标采集等横切关注点。
///
/// ```ignore
/// let mut shell = Shell::new_empty(vfs, resources, bus, home);
/// shell.add_before_hook(|cmd, _args, _ctx| {
///     if cmd == "sudo" { return Err(BlogError::PermissionDenied { path: "/".into() }); }
///     Ok(())
/// });
/// shell.add_after_hook(|cmd, _args, _ctx, result| {
///     log::info!("command `{cmd}` => {:?}", result.as_ref().map(|o| o.is_exit()));
/// });
/// ```
pub struct CommandMiddleware {
    before_hooks: Vec<BeforeCommandHook>,
    after_hooks:  Vec<AfterCommandHook>,
}

impl CommandMiddleware {
    pub fn new() -> Self {
        Self {
            before_hooks: Vec::new(),
            after_hooks:  Vec::new(),
        }
    }

    pub fn add_before_hook(&mut self, hook: BeforeCommandHook) {
        self.before_hooks.push(hook);
    }

    pub fn add_after_hook(&mut self, hook: AfterCommandHook) {
        self.after_hooks.push(hook);
    }

    fn run_before(&self, cmd: &str, args: &[&str], ctx: &ShellContext) -> Result<()> {
        for hook in &self.before_hooks {
            hook(cmd, args, ctx)?;
        }
        Ok(())
    }

    fn run_after(&self, cmd: &str, args: &[&str], ctx: &ShellContext, result: &Result<CommandOutput>) {
        for hook in &self.after_hooks {
            hook(cmd, args, ctx, result);
        }
    }
}

impl Default for CommandMiddleware {
    fn default() -> Self { Self::new() }
}

/// Shell 引擎。
pub struct Shell {
    ctx:        ShellContext,
    commands:   CommandRegistry,
    middleware: CommandMiddleware,
}

impl Shell {
    /// 构造带全部默认命令的 Shell。
    pub fn new(vfs: VFS, resources: ResourceRegistry, bus: Box<dyn EventBus>, home: VPath) -> Self {
        let mut shell = Self {
            ctx:        ShellContext::new(vfs, resources, bus, home),
            commands:   CommandRegistry::new(),
            middleware: CommandMiddleware::new(),
        };
        commands::register_defaults(&mut shell.commands);
        shell.ctx.publish_event(Event::ShellInit { version: "0.1.0".into() }).ok();
        shell
    }

    /// 构造空 Shell（不注册任何命令），供外部 crate 自定义命令集。
    pub fn new_empty(vfs: VFS, resources: ResourceRegistry, bus: Box<dyn EventBus>, home: VPath) -> Self {
        let shell = Self {
            ctx:        ShellContext::new(vfs, resources, bus, home),
            commands:   CommandRegistry::new(),
            middleware: CommandMiddleware::new(),
        };
        shell.ctx.publish_event(Event::ShellInit { version: "0.1.0".into() }).ok();
        shell
    }

    /// 注册单个命令——供外部 crate 自定义命令集使用。
    pub fn register(&mut self, name: &'static str, handler: CommandHandler) {
        self.commands.register(name, handler);
    }

    /// 添加 before_command 钩子。
    ///
    /// 钩子按添加顺序执行；任一钩子返回 Err 即中止命令执行。
    pub fn add_before_hook(&mut self, hook: BeforeCommandHook) {
        self.middleware.add_before_hook(hook);
    }

    /// 添加 after_command 钩子。
    ///
    /// 钩子按添加顺序执行；所有钩子都会被调用（不短路）。
    pub fn add_after_hook(&mut self, hook: AfterCommandHook) {
        self.middleware.add_after_hook(hook);
    }

    pub fn ctx(&self) -> &ShellContext { &self.ctx }
    pub fn commands(&self) -> &CommandRegistry { &self.commands }

    /// 解析输入并执行命令。
    ///
    /// 执行流程：
    /// 1. 解析命令名和参数
    /// 2. 发布 `CommandRun` 事件
    /// 3. 运行 before_command 钩子（任一失败则中止）
    /// 4. 分发命令到 handler
    /// 5. 运行 after_command 钩子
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

        self.middleware.run_before(cmd, &args, &self.ctx)?;

        let result = match self.commands.dispatch(cmd, &args, &mut self.ctx) {
            Ok(output) => Ok(output),
            Err(BlogError::UnknownCommand { .. }) => {
                Ok(CommandOutput::text(format!("{cmd}: command not found. Type 'help' for available commands.")))
            }
            Err(e) => Err(e),
        };

        self.middleware.run_after(cmd, &args, &self.ctx, &result);

        result
    }
}

// ════════════════════════════════════════════════════════════
// ShellBuilder — 流式构造 Shell
// ════════════════════════════════════════════════════════════

/// Shell 构造器——提供流式 API 封装常见组装逻辑。
///
/// 默认值：
/// - `home`: `"/home/ysd"`
/// - `resources`: `ResourceRegistry::new()`
/// - `bus`: `LocalEventBus::new()`
/// - `default_commands`: 注册全部内置命令
///
/// ```ignore
/// let mut shell = ShellBuilder::new()
///     .storage(Box::new(default_memory_storage()))
///     .home("/home/ysd")
///     .default_commands(true)
///     .before_hook(Box::new(|cmd, _, _| { /* ... */ Ok(()) }))
///     .build();
/// ```
pub struct ShellBuilder {
    storage:           Option<Box<dyn ysd_storage::Storage>>,
    home:              VPath,
    resources:         Option<ResourceRegistry>,
    bus:               Option<Box<dyn EventBus>>,
    default_commands:  bool,
    extra_commands:    Vec<(&'static str, CommandHandler)>,
    before_hooks:      Vec<BeforeCommandHook>,
    after_hooks:       Vec<AfterCommandHook>,
}

impl ShellBuilder {
    /// 创建构造器，使用默认值。
    pub fn new() -> Self {
        Self {
            storage:          None,
            home:             VPath::from("/home/ysd"),
            resources:        None,
            bus:              None,
            default_commands: true,
            extra_commands:   Vec::new(),
            before_hooks:     Vec::new(),
            after_hooks:      Vec::new(),
        }
    }

    /// 设置存储后端（必需，`build()` 时若未设置则 panic）。
    pub fn storage(mut self, s: Box<dyn ysd_storage::Storage>) -> Self {
        self.storage = Some(s);
        self
    }

    /// 设置 home 目录。
    pub fn home(mut self, h: impl Into<VPath>) -> Self {
        self.home = h.into();
        self
    }

    /// 设置自定义 ResourceRegistry。
    pub fn resources(mut self, r: ResourceRegistry) -> Self {
        self.resources = Some(r);
        self
    }

    /// 设置自定义 EventBus。
    pub fn bus(mut self, b: Box<dyn EventBus>) -> Self {
        self.bus = Some(b);
        self
    }

    /// 是否注册全部内置命令（默认 true）。
    pub fn default_commands(mut self, yes: bool) -> Self {
        self.default_commands = yes;
        self
    }

    /// 注册额外命令。
    pub fn command(mut self, name: &'static str, handler: CommandHandler) -> Self {
        self.extra_commands.push((name, handler));
        self
    }

    /// 添加 before_command 钩子。
    pub fn before_hook(mut self, hook: BeforeCommandHook) -> Self {
        self.before_hooks.push(hook);
        self
    }

    /// 添加 after_command 钩子。
    pub fn after_hook(mut self, hook: AfterCommandHook) -> Self {
        self.after_hooks.push(hook);
        self
    }

    /// 消费构造器，产出 Shell。
    ///
    /// # Panics
    /// 若未设置 `storage` 则 panic。
    pub fn build(self) -> Shell {
        let storage = self.storage.expect("ShellBuilder::build() requires .storage()");
        let vfs = VFS::new(storage);
        let resources = self.resources.unwrap_or_default();
        let bus = self.bus.unwrap_or_else(|| Box::new(LocalEventBus::new()));

        let mut shell = if self.default_commands {
            Shell::new(vfs, resources, bus, self.home)
        } else {
            Shell::new_empty(vfs, resources, bus, self.home)
        };

        for (name, handler) in self.extra_commands {
            shell.register(name, handler);
        }
        for hook in self.before_hooks {
            shell.add_before_hook(hook);
        }
        for hook in self.after_hooks {
            shell.add_after_hook(hook);
        }

        shell
    }
}

impl Default for ShellBuilder {
    fn default() -> Self { Self::new() }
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

    // ──────────────── friends 命令测试 ────────────────

    fn setup_shell_with_friends() -> Shell {
        use std::collections::HashMap;
        use ysd_storage::{infer_mime, MemoryStorage};

        let mut files = HashMap::new();
        let mut dirs  = HashMap::new();
        let mut metas = HashMap::new();

        files.insert("/home/friends/alice/card.md".to_string(),
            b"---\nslug: alice\nname: Alice\nurl: https://alice.example.com\navatar: https://alice.example.com/avatar.png\ndescription: Rust dev\n---\n# Alice\n".to_vec());
        files.insert("/home/friends/bob/card.md".to_string(),
            b"---\nslug: bob\nname: Bob\nurl: https://bob.io\ndescription: Linux dev\n---\n# Bob\n".to_vec());

        dirs.insert("/".to_string(), vec!["home".to_string()]);
        dirs.insert("/home".to_string(), vec!["friends".to_string()]);
        dirs.insert("/home/friends".to_string(), vec!["alice".to_string(), "bob".to_string()]);
        dirs.insert("/home/friends/alice".to_string(), vec!["card.md".to_string()]);
        dirs.insert("/home/friends/bob".to_string(), vec!["card.md".to_string()]);
        for p in ["/", "/home", "/home/friends", "/home/friends/alice", "/home/friends/bob"] {
            metas.insert(p.to_string(), ysd_types::EntryMeta { size: 0, modified: None, mime: None });
        }
        metas.insert("/home/friends/alice/card.md".to_string(), ysd_types::EntryMeta { size: 0, modified: None, mime: infer_mime("card.md") });
        metas.insert("/home/friends/bob/card.md".to_string(), ysd_types::EntryMeta { size: 0, modified: None, mime: infer_mime("card.md") });

        let storage = MemoryStorage::from_maps(files, dirs, metas);
        let vfs = VFS::new(Box::new(storage));
        let resources = ResourceRegistry::new();
        let bus = Box::new(LocalEventBus::new());
        Shell::new(vfs, resources, bus, "/home/ysd".into())
    }

    #[test]
    fn friends_command_returns_html_with_avatars() {
        let mut shell = setup_shell_with_friends();
        let out = shell.run_command("friends").unwrap();
        let html = match out {
            CommandOutput::Html(h) => h,
            other => panic!("expected Html, got {:?}", other),
        };
        assert!(html.contains("<img"), "alice's card should render <img>; got: {}", html);
        assert!(html.contains("https://alice.example.com/avatar.png"));
        assert!(html.contains("Bob"), "bob's card should appear");
        assert!(html.contains("Alice"));
    }

    #[test]
    fn friends_command_empty_returns_text() {
        let mut shell = setup_shell();
        let out = shell.run_command("friends").unwrap();
        let text = out.into_text();
        assert!(text.contains("no friends"));
    }

    // ──────────────── git log 测试 ────────────────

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

    // ──────────────── 中间件钩子测试 ────────────────

    #[test]
    fn before_hook_blocks_command() {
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
        let mut shell = Shell::new(vfs, resources, bus, "/home/ysd".into());

        fn block_sudo(cmd: &str, _args: &[&str], _ctx: &ShellContext) -> Result<()> {
            if cmd == "sudo" {
                return Err(BlogError::PermissionDenied { path: "/".into() });
            }
            Ok(())
        }
        shell.add_before_hook(Box::new(block_sudo));

        let e = shell.run_command("sudo love").unwrap_err();
        assert!(matches!(e, BlogError::PermissionDenied { .. }), "before hook should block sudo; got: {e:?}");

        let out = shell.run_command("help").unwrap();
        assert!(out.into_text().contains("ls"), "non-blocked commands should still work");
    }

    #[test]
    fn after_hook_observes_result() {
        use std::collections::HashMap;
        use std::sync::{Arc, Mutex};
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
        let mut shell = Shell::new(vfs, resources, bus, "/home/ysd".into());

        let observed: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let observed_clone = observed.clone();
        let hook = move |cmd: &str, _args: &[&str], _ctx: &ShellContext, result: &Result<CommandOutput>| {
            let status = if result.is_ok() { "ok" } else { "err" };
            observed_clone.lock().unwrap().push(format!("{cmd}:{status}"));
        };
        shell.add_after_hook(Box::new(hook));

        shell.run_command("help").unwrap();
        shell.run_command("exit").unwrap();

        let log = observed.lock().unwrap();
        assert!(log.iter().any(|s| s == "help:ok"), "after hook should observe help; got: {log:?}");
        assert!(log.iter().any(|s| s == "exit:ok"), "after hook should observe exit; got: {log:?}");
    }

    // ──────────────── ShellBuilder 测试 ────────────────

    fn minimal_storage() -> Box<dyn ysd_storage::Storage> {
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

        Box::new(MemoryStorage::from_maps(HashMap::new(), dirs, metas))
    }

    #[test]
    fn builder_with_defaults_registers_commands() {
        let mut shell = ShellBuilder::new()
            .storage(minimal_storage())
            .build();
        let out = shell.run_command("help").unwrap();
        assert!(out.into_text().contains("ls"), "builder with defaults should register built-in commands");
    }

    #[test]
    fn builder_without_defaults_has_no_commands() {
        let mut shell = ShellBuilder::new()
            .storage(minimal_storage())
            .default_commands(false)
            .build();
        let out = shell.run_command("ls").unwrap();
        assert!(out.into_text().contains("command not found"), "builder without defaults should have no commands");
    }

    #[test]
    fn builder_custom_home() {
        let mut shell = ShellBuilder::new()
            .storage(minimal_storage())
            .home("/home/ysd")
            .build();
        let out = shell.run_command("pwd").unwrap();
        assert_eq!(out, CommandOutput::text("/home/ysd"));
    }

    #[test]
    fn builder_extra_command() {
        fn cmd_hi(_args: &[&str], _ctx: &mut ShellContext) -> Result<CommandOutput> {
            Ok(CommandOutput::text("hi!"))
        }
        let mut shell = ShellBuilder::new()
            .storage(minimal_storage())
            .command("hi", cmd_hi)
            .build();
        let out = shell.run_command("hi").unwrap();
        assert_eq!(out, CommandOutput::text("hi!"));
    }

    #[test]
    fn builder_with_hooks() {
        let counter = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let c_before = counter.clone();
        let c_after  = counter.clone();

        let mut shell = ShellBuilder::new()
            .storage(minimal_storage())
            .before_hook(Box::new(move |_, _, _| {
                c_before.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                Ok(())
            }))
            .after_hook(Box::new(move |_, _, _, _| {
                c_after.fetch_add(10, std::sync::atomic::Ordering::SeqCst);
            }))
            .build();

        shell.run_command("pwd").unwrap();
        assert_eq!(counter.load(std::sync::atomic::Ordering::SeqCst), 11, "before=1 + after=10");
    }

    #[test]
    #[should_panic(expected = "ShellBuilder::build() requires .storage()")]
    fn builder_panics_without_storage() {
        let _ = ShellBuilder::new().build();
    }
}
