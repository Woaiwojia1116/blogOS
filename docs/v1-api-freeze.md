# YSD Blog — v1.0 API Freeze

> Phase 1 合约文档。签名到 Phase 1 结束前不做 breaking change，只允许 additive 扩展。
> 创建日期：2026-07-09
> 最后更新：2026-07-10（合并 Phase 1 落地细节：normalize 规则集 / CommandHandler 签名 / MemoryStorage 初始数据集 / Markdown parser 策略）

---

## 设计原则

```
Linux 思想    → Everything has a path
Rust 思想     → Zero-cost abstraction, Trait driven design
Web 思想      → Event driven, Multi backend
```

### 职责分离铁律

```
VFS          只接收已 normalize 的绝对路径，把相对 → 绝对、做 validate
Storage      接收 &str，盲读写字节，不关心路径语法
Resource     纯函数 decode pipeline，无实例，type-level only
EventBus     sync first，Trait 预留 async 扩展
Dashboard    仅是 VFS 的 /etc/ 虚拟目录，不提供独立 API
```

### VFS 懒加载铁律

VFS **不缓存全量节点树**，Node 是临时 view，每次操作穿透到 Storage 重新拉取。
不存在 Storage 更新后 VFS 不同步的问题。

---

## 数据流

```
用户输入  "cat Documents/MCU/STM32/spi_dma.md"
   │
   ▼
VFS::resolve("/home/ysd", "Documents/MCU/STM32/spi_dma.md")
   │ → "/home/ysd/Documents/MCU/STM32/spi_dma.md"
   │ → validate()
   ▼
Shell 识别 cmd="cat", args=["Documents/MCU/STM32/spi_dma.md"]
   │
   ▼
CommandRegistry.dispatch(cmd, args, ctx)
   │
   ▼
CatCommand::execute(ctx)
   │  ├─ path = vfs.resolve(ctx.cwd(), args[0])
   │  ├─ bytes = storage.read(vfs.to_storage_key(&path))
   │  ├─ view = ResourceRegistry.decode(bytes, &path, mime)
   │  └─ ctx.bus.publish(Event::StorageRead { path })
   ▼
Terminal 渲染 (TTY / HTML / Vue)
```

---

## Phase 1 总步骤

```
前置准备（5min）
  □ 创建目录结构
  □ 初始化 Git
  □ 本文件落档
  □ 创建 backend/Cargo.toml workspace
  □ 创建 5 个 crate: ysd-error, ysd-storage, ysd-resource, ysd-core, ysd-cli

Step 1.1   ysd-error           → BlogError (13 变体) + Result<T>                      → cargo check
Step 1.1.5 ysd-types           → VPath, EntryKind, EntryMeta, DirEntry, DirList       → cargo check
Step 1.2   ysd-storage         → Storage trait + MemoryStorage (硬编码数据见 §6)       → cargo test
Step 1.3   ysd-resource        → Resource trait + ResourceRegistry + MarkdownResource  → cargo test
Step 1.4   ysd-core/vfs        → VNode + VFS + normalize 规则集（见 §4.1 + §5）        → cargo test
Step 1.5   ysd-core/shell      → Shell + CommandHandler（见 §7）+ ls,cd,pwd,cat,       → cargo test
                                       clear,help,exit
Step 1.6   ysd-core/event      → EventBus sync 版 + Shell 集成                       → cargo test
Step 1.7   ysd-cli             → REPL 壳                                         → cargo run 手动验证

Deferred to Phase 2+:
  tree, find, neofetch, git, sudo, Axum, Vue, WASM
```

---

## 目录结构（冻结）

```
ysd-blog/
├── docs/
│   ├── architecture.md
│   ├── api-freeze.md        ← 本文档
│   ├── roadmap.md
│   └── development.md
├── backend/
│   ├── Cargo.toml           (workspace root)
│   └── crates/
│       ├── ysd-error
│       ├── ysd-types        ← 零依赖：VPath, EntryKind, EntryMeta, DirEntry, DirList
│       ├── ysd-serde        (Phase 1 暂不冻结，随 MarkdownResource 演进)
│       ├── ysd-storage
│       ├── ysd-resource
│       ├── ysd-core         (含 vfs, shell, event, context 4 模块)
│       ├── ysd-server       (Deferred)
│       ├── ysd-cli
│       └── ysd-wasm         (Deferred)
└── frontend/                (Phase 2+)
```

---

## 1. ysd-error

### BlogError 枚举 — 13 变体

```rust
pub enum BlogError {
    // 系统层
    Io(String),
    NotFound                 { path: String },
    PermissionDenied         { path: String },
    AlreadyExists            { path: String },

    // VFS 层
    InvalidPath              { path: String, reason: String },
    NotADirectory            { path: String },
    NotAFile                 { path: String },

    // Resource / Serde 层
    ParseError               { path: String, detail: String },
    UnsupportedResourceType  { mime: String },

    // Shell 层
    UnknownCommand           { cmd: String },
    InvalidArguments         { cmd: String, expected: String, got: String },
    MissingArgument          { cmd: String, arg: String },

    // Server 层（预留）
    Internal(String),
}

pub type Result<T> = std::result::Result<T, BlogError>;
```

- `Clone + PartialEq` 供 WASM 序列化
- Phase 1 不做 Auth / Http / ConfigError

---

## 2. ysd-types — VFS 基础数据结构与路径类型

> **Step 1.1.5** — 所有 crate 共享的纯数据契约，零外部依赖（仅 std）。
> VFS 与 Storage 之间的"共同语言"。

```rust
pub type VPath = String;   // 未来升级为 pub struct VPath(String);

pub enum EntryKind { File, Dir }

pub struct EntryMeta {
    pub size:       u64,
    pub modified:   Option<u64>,       // MemoryStorage 无 mtime
    pub mime:       Option<String>,    // Resource 推断后才有
}

pub struct DirEntry {
    pub path:   VPath,       // /home/ysd/Documents/MCU/STM32/spi_dma.md
    pub name:   String,      // spi_dma.md
    pub kind:   EntryKind,
    pub meta:   EntryMeta,
}

pub type DirList = Vec<DirEntry>;

pub struct ResolvedPath {
    pub absolute:           VPath,
    pub is_absolute_input:  bool,
}
```

---

## 2.5 ysd-core / vfs — VFS struct 与路径解析

> 仅保留 VFS struct 与 resolve 行为。Node 数据已移至 ysd-types。

```rust
pub struct VFS {
    storage: Box<dyn Storage>,
    root:    VPath,          // "/"
    home:    VPath,          // "/home/ysd" — 默认 cwd
}

pub struct ResolvedPath {
    pub absolute:           VPath,
    pub is_absolute_input:  bool,
}

impl VFS {
    fn new(storage: Box<dyn Storage>) -> Self;
    fn resolve(&self, cwd: &VPath, input: &str) -> Result<ResolvedPath>;
    fn list_dir(&self, path: &VPath) -> Result<DirList>;       // 穿透到 Storage
    fn metadata(&self, path: &VPath) -> Result<EntryMeta>;     // 穿透到 Storage
    fn read(&self, path: &VPath) -> Result<Vec<u8>>;            // validate + Storage
    fn exists(&self, path: &VPath) -> bool;
    fn home(&self) -> &VPath;
}
```

---

## 3. ysd-storage — Storage Trait

```rust
pub trait Storage: Send + Sync + 'static {
    /// 读取 — `path` 是 VFS 传下来的已 normalize 绝对路径
    fn read(&self, path: &str) -> Result<Vec<u8>>;

    /// 列目录 — `path` 是已 normalize 的目录路径
    /// 返回的 DirEntry::path 也必须是 normalize 后的绝对路径
    fn list_dir(&self, path: &str) -> Result<DirList>;

    /// 元信息
    fn metadata(&self, path: &str) -> Result<EntryMeta>;

    /// 默认实现
    fn exists(&self, path: &str) -> bool {
        self.metadata(path).is_ok()
    }
}
```

**契约要点**：
- object-safe（无泛型、无 async、无返回 Self），`Box<dyn Storage>` 可存入 VFS
- `Send + Sync + 'static` 兼容 WASM + Server 双端
- 不透明读写，不做任何路径解释

**实现约束（冻结 — Step 1.2 落地）**：

- **数据结构**：`MemoryStorage` 使用 `HashMap<String, Vec<u8>>`（三个 map：`files`、`dirs`、`metas`）。序列化路径为 normalize 后的绝对路径，统一 `trim_end_matches('/')`，不保留尾部 `/`
- **数据加载**：唯一的运行时入口 是 `MemoryStorage::from_content_dir(path)`，从磁盘 `content/` 目录递归读取文件并映射到 VFS 路径（详见 §5 路径映射规则）。不再包含任何硬编码的 `.md` 数据 —— 所有文章置于 `content/posts/`，新增文章**零代码改动**
- **只读镜像**：Phase 1 不含 write / delete，MemoryStorage 无需 `RefCell / Mutex`
- **测试辅助**：`MemoryStorage::from_maps()`（`#[doc(hidden)]`）仅用于 inline fixture 构造，禁止生产代码调用
- **公共加载器**：
  - `ysd_storage::default_memory_storage()` — 运行时 CLI / WASM 公共入口：读 `YSD_CONTENT_DIR` 环境变量或自动向上回溯定位 `content/`
  - `ysd_storage::test_memory_storage()` — 同上但从测试视角定位 content/

**Phase 3 写入扩展预留（不实现，仅标注）**：

```rust
// Phase 3 引入，不破坏现有 Storage 实现
pub trait WritableStorage: Storage {
    fn write(&self, path: &str, data: &[u8]) -> Result<()>;
    fn delete(&self, path: &str) -> Result<()>;
    fn create_dir(&self, path: &str) -> Result<()>;
}
```

**Deferred 预留（未实现）**：

- 未来 Storage 可切换实现，但 Storage trait 不变；本 crate 目前只有 `MemoryStorage`

---

## 4. ysd-resource — Resource Trait

### 4.1 Resource trait — 全 static method，无实例

```rust
pub trait Resource: Send + Sync + 'static {
    fn matches(mime: &str, ext: &str) -> bool;
    fn decode(bytes: &[u8], path: &str) -> Result<ResourceView>;
    fn default_mime() -> &'static str;
}
```

### 4.2 ResourceView / ResourceKind

```rust
pub enum ResourceKind {
    Markdown,
    Image       { width: u32, height: u32 },
    Pdf,
    PlainText,
    Binary      { mime: String },
}

pub struct ResourceView {
    pub kind:     ResourceKind,
    pub meta:     serde_json::Value,   // frontmatter / exif / 页数
    pub summary:  String,              // cat 命令用这个
    pub full:     String;              // <article> 页面用这个
}
```

### 4.3 ResourceRegistry

```rust
pub struct ResourceRegistry {
    matchers: Vec<(&'static str, Box<dyn Fn(&str, &str) -> bool>)>,
    decoders: Vec<Box<dyn Fn(&[u8], &str) -> Result<ResourceView>>>,
}

impl ResourceRegistry {
    fn register<R: Resource>(&mut self);                         // 编译期类型展开
    fn decode(&self, bytes: &[u8], path: &str, mime: Option<&str>) -> Result<ResourceView>;
}
```

三资源：
- `markdown.rs` — frontmatter 解析 + markdown→HTML
- `image.rs` — Phase 2 预留
- `pdf.rs`  — Phase 2 预留

### 4.4 VFS Path Normalize 规则集（冻结）

Step 1.4 实现 `VFS::resolve` 时以此表为验收标准。

| # | 输入路径 | cwd | 预期输出 | 备注 |
|---|---------|-----|---------|------|
| 1 | `STM32` | `/home/ysd/Documents/MCU` | `Ok(/home/ysd/Documents/MCU/STM32)` | 基础相对路径 |
| 2 | `./STM32` | `/home/ysd/Documents/MCU` | `Ok(/home/ysd/Documents/MCU/STM32)` | 显式当前 |
| 3 | `../Linux` | `/home/ysd/Documents/MCU` | `Ok(/home/ysd/Documents/Linux)` | 父目录穿越 |
| 4 | `/etc/os.json` | 任意 | `Ok(/etc/os.json)` | 绝对路径忽略 cwd |
| 5 | `.` | `/home/ysd` | `Ok(/home/ysd)` | 原地不动 |
| 6 | `..` | `/home/ysd` | `Ok(/)` | 到达 root 即停 |
| 7 | `a//b///c` | `/home/ysd` | `Ok(/home/ysd/a/b/c)` | 中尾 `/` 压缩 |
| 8 | `STM32/` | `/home/ysd/Documents/MCU` | `Ok(/home/ysd/Documents/MCU/STM32)` | 尾部 `/` trim |
| 9 | `""` | `/home/ysd` | `Err(InvalidPath { reason: "empty path" })` | 空路径报错 |
| 10 | `"/../../etc"` | 任意 | `Err(InvalidPath { reason: "path escapes root" })` | 越界报错 |
| 11 | `../../../../etc/passwd` | `/home/ysd` | `Err(InvalidPath { reason: "path escapes root" })` | 防逃逸 |

**normalize 算法步骤**（Step 1.4 推荐实现方式）：

```
1. if input.starts_with('/') → absolute → tokens = split('/') 跳过空
   else → relative → tokens = [cwd.split('/'), input.split('/').skip_empty]
2. 维护 stack: Vec<String>
   for tok in tokens:
     "" | "." → continue
     ".."      → stack.pop()，若空则返回 InvalidPath "escapes root"
     other     → stack.push(tok)
3. result = "/" + stack.join("/")
4. if result == "" → result = "/"
```

---

## 5. MemoryStorage 初始数据集（冻结 — Step 1.2 灌入）

### 5.1 目录骨架

```
/
├── home/
│   ├── ysd/                        ← VFS home，cwd 起点
│   │   ├── Documents/
│   │   │   ├── MCU/
│   │   │   │   └── STM32/
│   │   │   │       ├── spi_dma.md
│   │   │   │       └── nvic.md
│   │   │   ├── RTOS/
│   │   │   │   └── freertos_task.md
│   │   │   └── Linux/
│   │   │       └── arch.md
│   │   ├── Projects/
│   │   │   ├── oled_game.md
│   │   │   └── bluetooth_car.md
│   │   └── welcome.md             ← home 根目录文章
│   └── friends/                   ← 友链区（多用户 = 友链）
│       ├── alice/
│       │   └── card.md            ← 友链卡片（合并 card.yaml + profile.md；含 url 字段）
│       └── bob/
│           └── card.md
└── etc/
    ├── os.json                    ← neofetch 预留
    └── friends.yaml               ← 友链注册中心
```

> 数据分布：STM32×2 / RTOS×1 / Linux×1 / Projects×2 / Documents root×0 / home root×1 (welcome.md) / friends×2 + /etc/os.json + /etc/friends.yaml
> 文件名全部小写（spi_dma.md 而非 SPI_DMA.md），与 content/posts/ 磁盘文件一一对应

### 5.2 文件格式（含 frontmatter schema）

#### 文章 frontmatter（.md，Step 1.3 MarkdownResource 的解析目标）

```yaml
---
title:       STM32 SPI DMA 踩坑记录     # 必填
date:        2026-05-20                  # 必填，ISO 日期
category:    MCU                         # 必填：MCU / RTOS / Linux / Projects
summary:     分析 DMA 配置错误导致 SPI 异常的问题。  # 必填
tags:        [STM32, SPI, DMA]           # 可选，Phase 1 为扁平 list
author:      ysd                         # 可选，默认 ysd
---
```

> ⚠️ **Phase 1 限制**：`tags` 字段仅支持扁平 `[a, b, c]` 序列。嵌套/复杂结构属 Deferred。

#### 友链 card frontmatter（card.yaml，与文章 schema 平行）

```yaml
---
slug:        alice                     # 必填，URL safe，映射到 /home/friends/alice/
name:        Alice's Lab                # 必填，显示名
url:         https://alice.example.com  # 必填，visit 命令跳转目标
avatar:      /home/friends/alice/avatar.png  # 可选
description: 嵌入式 Rust 开发者...     # 可选
tags:        [embedded, rust, stm32]   # 可选，Phase 1 为扁平 list
since:       2025-03-15                 # 必填，建立友链的日期
---
```

**关键约束**：Resource 层通过 `url` 字段存在 → 识别为"友链卡片"类型。`visit` 命令读取 `url` 字段后派发 `Event::OpenExternal { url }`，前端决定渲染方式。终端**永远不直接**调用 `window.open`。

### 5.3 spi_dma.md 示例内容（Step 1.7 演示用）

```
title:       STM32 SPI DMA 踩坑记录
date:        2026-05-20
category:    MCU
summary:     分析 DMA 配置错误导致 SPI 异常的问题，总结外设时钟、突发模式和 FIFO 阈值的耦合关系。
tags:        [STM32, SPI, DMA, W25Q64]

---

# STM32 SPI DMA 踩坑记录

## 背景

调试 W25Q64 外挂 Flash 时，SPI 中断模式正常但 DMA 模式一直 receipt timeout。

## 根因

1. 未使能 DMA 所在总线时钟（RCC_AHBENR）
2. DMA channel 未与 SPI peripheral 匹配
3. MemBurst / FifoThreshold 配置冲突

## 解决方案

在 `spi_init()` 之前先调用 `__HAL_RCC_DMA1_CLK_ENABLE()` ...（此处简写以演示 cat 输出）
```

### 5.4 /etc/os.json 示例内容（neofetch 预留）

```json
{
  "os": "Arch Linux",
  "kernel": "6.9.10-arch1-1",
  "focus": "Embedded",
  "uptime_days": 128,
  "projects_count": 20,
  "theme": "sakura-dark"
}
```

> Phase 1 只灌入文件不调 neofetch，neofetch 实现属 Deferred。

### 5.5 友链示例数据

#### /etc/friends.yaml（集中注册中心，供 `visit` 命令做 slug→目录 映射）

```yaml
friends:
  - slug:  alice
    name:  Alice's Lab
    url:   https://alice.example.com
    since: 2025-03-15
    tags:  [embedded, rust]
  - slug:  bob
    name:  Bob's Notes
    url:   https://bob.io
    since: 2025-07-01
    tags:  [linux, ros2]
```

> 关系：`/etc/friends.yaml` 是"passwd"（快速索引），`/home/friends/<slug>/card.md` 是"home dir"（完整数据）。前者供 `visit alice` 做 slug→path 解析，后者供 `cat` 做全文渲染。

#### /home/friends/alice/card.md 示例（合并原 card.yaml + profile.md）

```markdown
---
slug:        alice
name:        Alice's Lab
url:         https://alice.example.com
avatar:      /home/friends/alice/avatar.png
description: 嵌入式 Rust 开发者，专注 RTOS 内核研究。
tags:        [embedded, rust, stm32]
since:       2025-03-15
---

# Alice's Lab

主要研究 RTOS 内核与 Rust embedded 生态。代表作：自制 Rust RTOS「Starlight」。

在我的博客 [ysd-blog](https://ysd.example.com) 中与 ysd 互相友链。
```

> **分流说明**：`url` 字段存在 → `ResourceKind::FriendCard`，cat 做友链卡片渲染；`url` 字段不存在 → `ResourceKind::Markdown`，标准文章渲染。复用 MarkdownResource 管道。
> **文件合并理由**：一个友链一个文件，减少同步负担；访问者 cat 看到完整渲染的友链页面而非 raw YAML；复用 MarkdownResource 管线，零新增 Resource 实现。

#### /home/friends/bob/card.md 示例

```markdown
---
slug:        bob
name:        Bob's Notes
url:         https://bob.io
avatar:      /home/friends/bob/avatar.png
description: Linux 内核爱好者，专注驱动开发与 ROS2。
tags:        [linux, ros2, driver]
since:       2025-07-01
---

# Bob's Notes

Linux 内核与驱动开发笔记。维护一个 ROS2 教程系列。

与 ysd 在嵌入式领域有深度合作。
```

---

## 6. ysd-core / shell — CommandHandler 签名（冻结）

### 6.1 命令 handler type alias

```rust
pub type CommandHandler = fn(args: &[&str], ctx: &mut ShellContext) -> Result<String>;
```

**取代了 API Freeze 文档旧版的伪代码注释 `Fn(&[&str], &VFS) -> Result<String>`，修正原因**：
- handler 需同时访问 VFS + ResourceRegistry，抽取为 `ShellContext` 结构体避免签名爆炸
- `args: &[&str]` 而非 `Vec<String>` 减少 clone（命令参数通常只读）
- 返回 `String` 而非 enum，格式化留在 handler，Vue 端读到即渲染
- `&mut ShellContext` 而非 `&ShellContext`：cd 命令需调用 `ctx.set_cwd()` 修改 cwd，必须可变引用

### 6.2 ShellContext

```rust
pub struct ShellContext {
    vfs:       VFS,
    resources: ResourceRegistry,
    cwd:       RefCell<VPath>,             // 内部可变性，cd 命令可改
    bus:       Box<dyn EventBus>,
}

impl ShellContext {
    pub fn vfs(&self)        -> &VFS;
    pub fn resources(&self)  -> &ResourceRegistry;
    pub fn cwd(&self)        -> Ref<'_, VPath>;          // 读取 cwd
    pub fn set_cwd(&self, path: VPath);                    // 写入 cwd（cd 命令用）
    pub fn publish_event(&self, event: Event) -> Result<()>; // 便捷封装 bus.publish
}
```

> **设计要点**：
> - `cwd: RefCell<VPath>` 实现内部可变性：handler 拿 `&ShellContext` 即可调 `set_cwd`，无需 `&mut self` 穿越调用栈
> - 友链场景：`visit alice` → `set_cwd("/home/friends/alice")` + `publish_event(OpenExternal { url })`，两条都在 ShellContext 内部解决
> - `RefCell` 是零成本抽象（单线程下无锁），Phase 1 CLI/WASM 都是单线程，不会 panic
> - 未来若 Server 需多线程：替换为 `RwLock<VPath>` 即可，接口不变

### 6.3 CommandRegistry struct

```rust
pub struct CommandRegistry {
    handlers: HashMap<&'static str, CommandHandler>,
}

impl CommandRegistry {
    pub fn new() -> Self;
    pub fn register(&mut self, name: &'static str, h: CommandHandler);
    pub fn dispatch(&self, cmd: &str, args: &[&str], ctx: &mut ShellContext) -> Result<String>;
}
```

### 6.4 Shell struct

```rust
pub struct Shell {
    vfs:         VFS,
    resources:   ResourceRegistry,
    commands:    CommandRegistry,
    bus:         Box<dyn EventBus>,
    cwd:         VPath,
}

impl Shell {
    pub fn new(vfs: VFS, bus: Box<dyn EventBus>) -> Self;
    pub fn run_command(&mut self, input: &str) -> Result<String>;
    pub fn cwd(&self) -> &VPath;
}
```

### 6.5 Phase 1 内置命令清单

| 命令 | handler 函数 | 行为 | 状态 |
|------|-------------|------|------|
| `ls` | `cmd_ls` | 列当前目录，支持 `ls <path>` | Phase 1 |
| `cd` | `cmd_cd` | 切换 cwd，支持相对/绝对路径 | Phase 1 |
| `pwd` | `cmd_pwd` | 打印 cwd | Phase 1 |
| `cat` | `cmd_cat` | 读文件 + Resource 解码（含友链卡片特殊渲染） | Phase 1 |
| `clear` | `cmd_clear` | 清屏（REPL 层实现，handler 返回空串） | Phase 1 |
| `help` | `cmd_help` | 列出可用命令 | Phase 1 |
| `exit` | `cmd_exit` | 退出 REPL（REPL 层实现，handler 返回空串） | Phase 1 |
| `visit` | `cmd_visit` | 友链跳转：读 card.yaml → 派发 `Event::OpenExternal { url }` | **Phase 2** |
| `tree` | — | 递归列目录 | **Deferred** |
| `find` | — | 搜索文件名/内容 | **Deferred** |
| `neofetch` | — | 系统信息展示 | **Deferred** |
| `git` | — | 学习历程 | **Deferred** |
| `sudo` | — | 彩蛋 | **Deferred** |

> **友链命令设计原则**：
> - `visit alice` 是 slug→path 解析 + 事件派发，**不直接**调用 `window.open`
> - 终端只发 `Event::OpenExternal { url }`，前端（Vue / CLI / TUI）按自己方式处理
> - Vue 端：`window.open(url, "_blank")`；CLI 端：`println!("→ {}", url)` + 可选 `open::that(url)`
> - Phase 1 灌入友链数据（alice, bob），`visit` 命令实现留 Phase 2

---

## 7. ysd-core / event — EventBus（冻结）

```rust
pub enum Event {
    ShellInit       { version: String },
    CommandRun      { cmd: String, args: Vec<String> },
    StorageRead     { path: String },
    StorageList     { path: String },
    CwdChanged      { from: VPath, to: VPath },
    /// 友链跳转事件：visit 命令派发，前端决定如何打开
    OpenExternal    { url: String },
}

pub trait EventBus: Send + Sync {
    fn publish(&self, event: Event) -> Result<(), BlogError>;
    fn subscribe(&mut self, handler: Box<dyn Fn(&Event)>) -> SubscriptionId;
}

pub struct SubscriptionId(pub usize);

// Phase 1 实现
pub struct LocalEventBus {
    handlers: Vec<Box<dyn Fn(&Event)>>,
}

// 未来 async 实现（Deferred）
// pub struct AsyncEventBus { tx: tokio::sync::broadcast::Sender<Event> }
```

---

## 8. ysd-resource / markdown — frontmatter parser 策略（冻结）

**Phase 1 决策：手写字符串切片 parser，零依赖。**

```rust
// ysd-resource/src/markdown.rs

impl Resource for MarkdownResource {
    fn matches(mime: &str, ext: &str) -> bool {
        mime == "text/markdown" || ext.eq_ignore_ascii_case("md")
    }

    fn decode(bytes: &[u8], path: &str) -> Result<ResourceView> {
        let text = std::str::from_utf8(bytes)
            .map_err(|e| BlogError::ParseError { path: path.into(), detail: e.to_string() })?;

        // 1. 切 frontmatter（--- ... ---）
        // 2. 逐行 split(':') 取 key: value
        // 3. 剩余 body 走 markdown→HTML（Phase 1 用 pulldown-cmark 或 hand-roll）
        // 4. 组装 ResourceView { kind: Markdown, meta: json!(frontmatter), summary, full }
    }

    fn default_mime() -> &'static str { "text/markdown" }
}
```

**限制与 TODO**：

- ✅ 支持：扁平字段 `title: xxx`、`tags: [a, b]`
- ⚠️ 不支持：嵌套 YAML、多行字符串、`>` 折叠块
- 📌 TODO：当需要嵌套结构时，切换为 `serde_yaml` 并在此处标注 commit hash

---

## 9. Dashboard 文件布局（VFS /etc/ 风格）

```
/
├── etc/
│   ├── os.json          — neofetch 读取（OS 名、版本、内核）
│   ├── friends.yaml     — 友链注册中心（visit 命令解析）
│   ├── uptime           — 系统运行时间
│   ├── features.yaml    — skills 命令读（RPG 风格技能树）
│   └── projects.yaml    — 项目展示
├── home/
│   ├── ysd/             — 文章与项目
│   └── friends/         — 友链完整数据（每个友链一个目录）
│       └── <slug>/
│           ├── card.yaml    — 元数据，供 cat 渲染
│           └── profile.md   — 详细介绍（可选）
```

Dashboard 前端只需按 VFS 响应渲染，无独立 API。
友链区 `/home/friends/` 同样由 VFS 列目录 → cat 读 → visit 跳转，完全复用现有管线。

---

## 10. Phase 1 数据加载策略

```
Phase 1：磁盘加载 + HashMap 内存索引
  startup:
    YSD_CONTENT_DIR 环境变量 或 自动回溯定位 content/
  → MemoryStorage::from_content_dir(content_dir)
  → HashMap<String, Vec<u8>> 全量驻留内存
  → 离线可用、零延迟

  新增文章：直接往 content/posts/ 写 .md → 零代码改动
  路径映射：content/posts/<cat>/<sub>/a.md
            → /home/ysd/Documents/<CAT>/<SUB>/a.md
            顶层 welcome.md → /home/ysd/welcome.md

Phase 2：WASM 复用同一 from_content_dir
  → WASM bundle 可内嵌 content/ 为虚拟 FS，或暴露 bindgen 接口
     由 JS 侧把文件列表注入 MemoryStorage::from_maps()

Phase 3+：Axum fetch 通道（在线编辑 + 实时同步）
  → fetch("/api/posts")
  → 在线编辑 + 实时同步
```

---

## 11. v1.0 影响面矩阵

| 改动项 | 允许 | 禁止 |
|--------|------|------|
| BlogError 加新变体 | ✅ additive | ❌ 改已有变体字段 |
| DirEntry / EntryMeta 加字段 | ✅ `Option<T>` downward compat | ❌ 删字段 |
| Storage trait 加方法 | ❌ | ❌ 任何已有 trait method 改动 |
| ResourceKind 加变体 | ✅ additive | ❌ 改已有变体 |
| VFS 字段/方法 | ✅ 加方法 | ❌ 改已有方法签名 |
| CommandHandler 签名 | ❌ | ❌ 改参数/返回类型 |
| Event 枚举加变体 | ✅ additive | ❌ 改已有变体字段 |
| MemoryStorage 初始数据 | ✅ 加文件 | ❌ 删已有文件（影响已有 test） |

---

## 12. 总览表

| crate | 核心类型 | Phase 1 签名 |
|-------|---------|------------|
| ysd-error | `BlogError { 13 变体 }`, `Result<T>` | 冻结 |
| ysd-types | `VPath=String`, `EntryKind`, `EntryMeta`, `DirEntry`, `DirList` | 冻结 |
| ysd-core/vfs | `VFS`, `ResolvedPath`（引用 ysd-types） | 冻结 |
| ysd-storage | `trait Storage { read, list_dir, metadata, exists }` | 冻结 |
| ysd-resource | `trait Resource { matches, decode, default_mime }`, `ResourceView`, `ResourceRegistry` | 冻结 |
| ysd-core/shell | `Shell`, `CommandRegistry`, `ShellContext`, `CommandHandler`, 7 内置命令 | 冻结 |
| ysd-core/event | `Event { 6 变体 }`, `EventBus`, `LocalEventBus` | 冻结 |
| ysd-serde | JSON, YAML 底层 | 未冻结（暂无外部依赖） |
| ysd-server | Axum HTTP / WebSocket | 未冻结（Deferred） |
| ysd-cli | REPL | 依赖上述冻结 crate，可自行演化 |
| ysd-wasm | wasm-bindgen 桥 | 依赖上述冻结 crate，可自行演化 |

---

*本文档为 v1.0 合约基线。任何对已冻结签名的改动必须经过评审。*
