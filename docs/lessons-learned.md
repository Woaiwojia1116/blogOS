# 经验教训汇总（Lessons Learned）

> 在项目实践中踩过的坑、付出的排查代价、以及提炼出的防范规则。
> 每条按「现象 → 根因 → 防范」三段记录，方便后人快速吸收，避免重复踩坑。

---

## 001 · Trunk wasm-opt 参数必须通过 HTML 属性传递，Trunk.toml 不支持

- **日期**：2026-07-15
- **现象**：`trunk build --release` 失败，wasm-opt 报错 `memory.copy operations require bulk memory operations [--enable-bulk-memory-opt]`。
- **最初（错误）的修复尝试**：在 `Trunk.toml` 里写 `[build.profile.release] wasm-opt = ["-Oz", "--enable-bulk-memory-opt"]`，**以为**这样就能把 `--enable-bulk-memory-opt` 传给 wasm-opt。实际无效，报错依旧。
- **排查过程**：重读 trunk 源码 `trunk-0.21.14/src/pipelines/rust/mod.rs` 后确认：
  1. 顶层 `Configuration` 结构体只有 `core / build / tools / hooks / watch / serve / clean / proxies` 八个字段；
  2. `Build` 结构体没有 `profile.release` 子段，更没有 `wasm-opt` 数组字段；
  3. trunk 的 serde 反序列化**没加 `deny_unknown_fields`**，所以 `[build.profile.release]` 被静默忽略，**完全不报错也不生效**——这是最隐蔽的地方；
  4. trunk 接受 wasm-opt 额外参数的**唯一通道**是 `index.html` 里 `<link data-trunk rel="rust">` 的 **`data-wasm-opt-params`** 属性（对应源码中的 `wasm_opt_params` 字段，见 `mod.rs:174-179`、调用处 `mod.rs:936-940`）。
- **正确修复**：在 `backend/crates/ysd-wasm/index.html` 的 rust link 标签上添加 HTML 属性：
  ```html
  <link data-trunk rel="rust"
        data-crate="ysd-wasm"
        data-wasm-opt="z"
        data-wasm-opt-params="--enable-bulk-memory-opt"
        data-reference-types="false" />
  ```
  并将 `Trunk.toml` 里那段无效的 `[build.profile.release]` 整段删掉。
- **根因**：把「Trunk 配置」和「HTML 属性」两套机制混淆了。Trunk 的 wasm-opt 优化等级（`-O` 系列）和额外 feature flag，全部由入口 HTML 上的 `data-wasm-opt` / `data-wasm-opt-params` / `data-reference-types` 等**数据属性**控制，Trunk.toml 对此**零控制能力**。
- **防范规则**：
  1. **改 wasm-opt 行为前，先查 trunk 源码 `src/pipelines/rust/mod.rs`**，不要凭「别的构建工具习惯」脑补 Trunk.toml 字段；
  2. 想当然的「看起来合理」的 Trunk.toml 字段，如果 trunk 没有文档/源码支撑，**默认当它不存在**——trunk 不报 unknown key 错误，静默忽略是默认行为；
  3. 添加任何 Trunk.toml 新段落后，务必用 `trunk build --release -v` 看 wasm-opt 实际调用参数，**验证字段真的被读取**，而不是假设它生效了；
  4. 配置文件的「死代码」比「错代码」更危险：后者至少报错，前者沉默地制造虚假安全感。

---

## 如何新增条目

新增一条时，复制下面的模板并**递增编号**，保持最新条目在文档最上方：

```markdown
## 002 · <一句话标题>

- **日期**：YYYY-MM-DD
- **现象**：……
- **最初（错误）的修复尝试**：（可选）
- **排查过程**：……
- **正确修复**：……
- **根因**：……
- **防范规则**：
  1. ……
  2. ……
```
