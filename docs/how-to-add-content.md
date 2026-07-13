# 添加内容引导

本博客的所有内容都来自 `content/` 目录。**无需改任何代码**，只要按下面的格式添加文件、重启 `trunk serve`，新内容就会同时出现在浏览器终端和 CLI 里。

---

## 目录

- [一、添加文章](#一添加文章)
  - [1. 在 home 根目录放一篇文章](#1-在-home-根目录放一篇文章)
  - [2. 按分类放置（推荐）](#2-按分类放置推荐)
  - [3. 文章 frontmatter 字段一览](#3-文章-frontmatter-字段一览)
- [二、添加友链](#二添加友链)
  - [1. 创建友链 slug 目录和 `card.md`](#1-创建友链-slug-目录和-cardmd)
  - [2. 友链 `card.md` frontmatter 字段一览](#2-友链-cardmd-frontmatter-字段一览)
  - [3. 注册到 `etc/friends.yaml`](#3-注册到-etcfriendsyaml)
  - [4. 添加头像（可选）](#4-添加头像可选)
- [三、静态资源（`assets/`）](#三静态资源assets)
  - [1. 目录约定](#1-目录约定)
  - [2. 新增一个文件的步骤](#2-新增一个文件的步骤)
  - [3. 友链头像放哪里？](#3-友链头像放哪里)
- [四、路径映射速查表](#四路径映射速查表)
- [五、生效步骤](#五生效步骤)
- [六、新增分类](#六新增分类)

---

## 一、添加文章

文章使用 Markdown 格式，以YAML frontmatter 开头（`---` 包裹的元数据块），后面接正文。

### 1. 在 home 根目录放一篇文章

把 `.md` 文件直接放在 `content/posts/` 下，它会自动映射到 VFS 的 `/home/ysd/` 根目录：

```
content/posts/my-first-post.md   →   /home/ysd/my-first-post.md
```

> 参考现有文件：`content/posts/welcome.md`

### 2. 按分类放置（推荐）

在 `content/posts/` 下建一个**全小写**的子目录，作为文章分类。子目录名称会被自动转为大写作为 VFS 路径：

```
content/posts/mcu/stm32/spi_dma.md        →  /home/ysd/Documents/MCU/STM32/spi_dma.md
content/posts/rtos/freertos_task.md       →  /home/ysd/Documents/RTOS/freertos_task.md
content/posts/linux/arch.md               →  /home/ysd/Documents/Linux/arch.md
```

支持多级嵌套，每一级目录名都会被**自动大写**：

```
content/posts/<cat>/<sub>/<deep>/xxx.md   →  /home/ysd/Documents/<CAT>/<SUB>/<DEEP>/xxx.md
```

> 内置分类大小写映射：`mcu → MCU`、`rtos → RTOS`、`linux → Linux`。
> 未显式配置的分类，目录名会被直接改为大写（例如 `fpga → FPGA`）。

### 3. 文章 frontmatter 字段一览

下面是一个完整示例（`content/posts/linux/arch.md`）：

```markdown
---
title:       Arch Linux 配置手记        # 文章标题（必填）
date:        2026-02-01                # 发布日期（必填）
category:    Linux                     # 分类（建议填写，与目录名对应）
summary:     记录 Arch Linux 安装...   # 摘要（建议填写）
tags:        [Arch, Linux, config]     # 标签列表（可选）
author:      ysd                       # 作者（可选）
---

# Arch Linux 配置手记

这里写正文...
```

> **注意**：frontmatter **必须**是文件的第一组内容；`---` 分隔符**前后不能**留空行。

字段约束：

| 字段 | 是否必填 | 说明 |
|------|---------|------|
| `title` | ✅ 必填 | 文章标题 |
| `date` | ✅ 必填 | `YYYY-MM-DD` 格式 |
| `category` | 建议填写 | 展示用分类名 |
| `summary` | 建议填写 | 一句话摘要 |
| `tags` | 可选 | 字符串数组 `[a, b, c]` |
| `author` | 可选 | 作者名 |

---

## 二、添加友链

友链由**两部分**组成：`content/friends/<slug>/card.md`（卡片数据）+ `content/etc/friends.yaml`（索引注册）。两者缺一不可。

### 1. 创建友链 slug 目录和 `card.md`

在 `content/friends/` 下建一个用**英文 slug**（建议全小写）命名的小目录，里面放一个 `card.md`：

```
content/friends/alice/card.md   →   /home/friends/alice/card.md
content/friends/bob/card.md     →   /home/friends/bob/card.md
```

> slug 目录名**不要**用中文或空格——它同时是 URL slug 和 VFS 目录名。

### 2. 友链 `card.md` frontmatter 字段一览

下面是一个完整示例（`content/friends/alice/card.md`）：

```markdown
---
slug:        alice                               # slug（必填，与目录名一致）
name:        Alice's Lab                         # 展示名称（必填）
url:         https://alice.example.com            # 外链地址（必填）
avatar:      /home/friends/alice/avatar.png       # 头像路径（可选）
description: 嵌入式 Rust 开发者，专注 RTOS...     # 一句话描述（建议填写）
tags:        [embedded, rust, stm32]              # 标签（可选）
since:       2025-03-15                           # 建站/友链起始日（可选）
---

# Alice's Lab

这里写正文介绍...
```

字段约束：

| 字段 | 是否必填 | 说明 |
|------|---------|------|
| `slug` | ✅ 必填 | 英文标识，**必须**与目录名一致 |
| `name` | ✅ 必填 | 友链展示名称 |
| `url` | ✅ 必填 | 外链网址（带 `https://`） |
| `description` | 建议填写 | 一句话介绍 |
| `avatar` | 可选 | 头像 URL（推荐用外部 URL，参见 [三、静态资源 §3](#3-友链头像放哪里） |
| `tags` | 可选 | 字符串数组 |
| `since` | 可选 | `YYYY-MM-DD` 格式 |

> 为什么 `url` 是必填的？因为 `ysd-resource` 用 frontmatter 中**是否包含 `url` 字段**来判断一张 `.md` 是「友链卡片」还是普通文章，从而使用不同的渲染模板。**没有 `url` 的 `card.md` 会被当作普通文章渲染**。

### 3. 注册到 `etc/friends.yaml`

打开 `content/etc/friends.yaml`，在 `friends` 列表末尾追加一项：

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
  - slug:  carol           # ← 新增
    name:  Carol's Blog    # ← 新增
    url:   https://carol.example.com
    since: 2026-01-01
    tags:  [fpga, verilog]
```

> 这个文件是 `visit` 命令的 slug 索引——只有在 `friends.yaml` 里注册过的 slug，才能用 `visit <slug>` 跳转。

### 4. 添加头像（可选）

把图片放进友链 slug 目录，并在 frontmatter `avatar` 字段里填写 VFS 路径：

```
content/friends/alice/avatar.png   →   /home/friends/alice/avatar.png
```

然后在 `card.md` 里写：

```yaml
avatar: /home/friends/alice/avatar.png
```

---

## 三、静态资源（`assets/`）

所有头像、预览图、图标、背景等**静态资源**统一放在 `assets/` 目录下。由 Trunk 在构建时自动拷贝到 `dist/assets/`，**零配置**。

> 为什么静态资源不放在 `content/` 里？  
> `content/` 由 `ysd-content::map_disk_to_vfs` 把文件逐一映射为 VFS 路径（编译期嵌入 .wasm）。  
> `assets/` 由 Trunk 整体拷贝到 `dist/`（走 Trunk 正常的资产管理链路，带 hash 指纹、浏览器缓存友好）。  
> **两条管线互不干扰**：文章内容走 VFS，静态资源走 Trunk。

### 1. 目录约定

```
backend/crates/ysd-wasm/assets/
├── icons/        ← favicon、UI 小图标（目前只有 favicon.svg）
├── images/       ← 预览图 / 封面（未来）
└── avatars/      ← 本地托管头像（未来；当前友链走外部 URL，见下）
```

### 2. 新增一个文件的步骤

以在 `assets/images/` 添加一张封面图为例：

1. **放文件**：把 `cover.png` 拷贝到 `assets/images/cover.png`
2. **登记到 Trunk**：在 `backend/crates/ysd-wasm/index.html` 的 `<head>` 区段里加一行：

   ```html
   <link data-trunk rel="copy" href="assets/images/cover.png" />
   ```

3. **在你的 HTML / CSS / JS 中引用它**：使用相对路径 `assets/images/cover.png`，Trunk 会自动把路径重写为带 hash 的发布路径
4. **重启 trunk serve（或 rebuild）**

> **要点**：只有声明了 `<link data-trunk rel="copy" .../>` 的文件才会被复制到 `dist/`。放进 `assets/` 但没声明的文件不会进构建产物，也不会报错——如果资源找不到，先检查登记是否遗漏。

Trunk 支持的 asset 类型速查：

| `rel` 值 | 用途 |
|----------|------|
| `copy` | 复制单个文件到 `dist/`，带 hash（图标、图片、字体等） |
| `copy-dir` | 复制整个目录到 `dist/` |
| `icon` | 专用于 favicon，复制到 `dist/` 根目录 |

### 3. 友链头像放哪里？

**友链头像不走本地 `assets/`**——当前设计中，`card.md` 的 `avatar` 字段填写**外部 URL**（如 `https://alice.example.com/avatar.png`），和 `assets/` 完全解耦。

```yaml
# content/friends/alice/card.md
slug:        alice
name:        Alice's Lab
url:         https://alice.example.com
avatar:      https://alice.example.com/avatar.png   # ← 外部 URL，不走 assets/
```

**为什么**：
- 友链是别人的站点，头像托管在对方服务器上，天然适合外链
- 把头像下载到本地意味着每次对方换头像你得手动同步，维护负担大
- `assets/` 打包进 `.wasm` 会增大体积；外链由浏览器缓存控制，零维护、零体积

> **未来如果要做「本地托管头像」**（比如给没有外链头像的友链兜底），再启用 `assets/avatars/` 并在 avatar 字段里填 VFS 路径。架构已预留，无需改代码即可扩展。

---

## 四、路径映射速查表

| 磁盘路径 (`content/...`) | VFS 路径 | 说明 |
|--------------------------|---------|------|
| `posts/xxx.md` | `/home/ysd/xxx.md` | 顶层文章 |
| `posts/<cat>/xxx.md` | `/home/ysd/Documents/<CAT>/xxx.md` | 一级分类文章 |
| `posts/<cat>/<sub>/xxx.md` | `/home/ysd/Documents/<CAT>/<SUB>/xxx.md` | 二级分类文章 |
| `projects/xxx.md` | `/home/ysd/Projects/xxx.md` | 项目页 |
| `friends/<slug>/card.md` | `/home/friends/<slug>/card.md` | 友链卡片 |
| `friends/<slug>/avatar.png` | `/home/friends/<slug>/avatar.png` | 友链头像 |
| `etc/xxx.json` / `etc/xxx.yaml` | `/etc/xxx.json` | 配置数据（fastfetch / visit 索引） |

> 所有路径都由 `ysd-content::map_disk_to_vfs` 这一处权威代码统一映射，磁盘与 VFS 永远保持同步。

---

## 四、生效步骤

1. 按上面的格式写好 `content/` 下的 .md 文件
2. 如果是友链，别忘了同步更新 `content/etc/friends.yaml`
3. 在仓库根目录重启 trunk 服务（或直接 rebuild）

```bash
# 开发模式（自动监听变更）
trunk serve

# 生产构建
trunk build --release
```

> `ysd-wasm/build.rs` 会在**编译期**把 `content/` 下的所有二进制内容通过 `include_bytes!` 嵌入 .wasm，所以新增文件后必须触发 trunk rebuild。

---

## 五、新增分类

如果你想加一个不在内置映射里的新分类（比如 `fpga`、`web`）：

1. **直接建目录即可，无需任何代码改动** —— 未显式配置的分类名会被自动转为大写：

   ```
   content/posts/fpga/xxx.md   →   /home/ysd/Documents/FPGA/xxx.md
   content/posts/web/xxx.md    →   /home/ysd/Documents/WEB/xxx.md
   ```

2. 如果你需要**自定义分类展示名称**（例如 `mcu` 想显示为 `Microcontroller` 而不是 `MCU`），需要修改 `ysd-content/src/lib.rs` 中 `VfsLayout::default_layout()` 的 `category_overrides`：

   ```rust
   category_overrides.insert("mcu".to_string(), "Microcontroller".to_string());
   ```

   > 这是**唯一一处**需要改代码的地方，改动后 trunk rebuild 即生效。

---

## 常见问题

**Q: 加了文件但是 `ls` / `cat` 看不到？**
A: 重启 `trunk serve`，或在仓库根目录重新跑 `trunk build --release`。内容是在**编译期**嵌入 wasm 的，不会热更新。

**Q: `visit <slug>` 提示找不到？**
A: 检查 `content/etc/friends.yaml` 里是否已注册该 slug，以及 slug 是否完全一致（大小写敏感）。

**Q: 文章 frontmatter 写错了会怎样？**
A: frontmatter 解析失败时会被当作纯文本文章处理（元数据丢失但正文仍可显示），不会崩溃。

**Q: 文件命名有什么限制？**
A: 文件名必须是 `.md` 格式（`ysd-resource` 只识别 `.md` 为 markdown）。友链 slug 目录名建议用英文小写 + 连字符。
