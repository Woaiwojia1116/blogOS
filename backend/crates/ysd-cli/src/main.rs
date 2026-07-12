//! # ysd-cli
//!
//! Phase 1 REPL 壳：接收用户输入 → 通过 ysd-core::Shell 执行 → 输出结果。
//!
//! 启动：
//! ```bash
//! cargo run -p ysd-cli
//! ```

use std::io::{self, Write};

use ysd_core::event::LocalEventBus;
use ysd_core::shell::Shell;
use ysd_resource::ResourceRegistry;
use ysd_storage::default_memory_storage;
use ysd_core::vfs::VFS;

fn main() {
    // 初始化 Shell
    let vfs       = VFS::new(Box::new(default_memory_storage()));
    let resources = ResourceRegistry::new();
    let bus       = Box::new(LocalEventBus::new());
    let mut shell = Shell::new(vfs, resources, bus, "/home/ysd".into());

    // 启动 banner
    print_banner();

    // REPL
    loop {
        print_prompt(&shell);
        io::stdout().flush().unwrap();

        let mut input = String::new();
        match io::stdin().read_line(&mut input) {
            Ok(0) => break,             // EOF
            Ok(_) => {}
            Err(e) => {
                eprintln!("read error: {e}");
                continue;
            }
        };

        match shell.run_command(&input) {
            Ok(output) => {
                if output == "__EXIT__" {
                    println!("🌸 Goodbye from ysd's Knowledge OS.");
                    break;
                }
                if output == "__CLEAR__" {
                    // ANSI 清屏序列
                    print!("\x1B[2J\x1B[H");
                    print_banner();
                    continue;
                }
                if !output.is_empty() {
                    println!("{output}");
                }
            }
            Err(e) => eprintln!("Error: {e}"),
        }
    }
}

fn print_banner() {
    println!("╔══════════════════════════════════════════╗");
    println!("║   ysd-blog Knowledge OS v0.1.0           ║");
    println!("║   Type 'help' for commands.              ║");
    println!("╚══════════════════════════════════════════╝");
}

fn print_prompt(shell: &Shell) {
    let cwd = shell.ctx().cwd();
    print!("ysd@blog:{cwd}$ ");
}
