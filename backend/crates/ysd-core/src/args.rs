//! # ysd-core / args
//!
//! 轻量参数解析器——支持 `--flag` / `--key=value` / `--key value` 等 GNU 风格参数。
//!
//! 设计目标：
//! - 零依赖，纯 std 实现
//! - 向后兼容：`CommandHandler` 仍接收 `&[&str]`，命令可按需构造 `ParsedArgs`
//! - 不做子命令、互斥组、类型转换等重逻辑——那是 `clap` 的领域
//!
//! ```ignore
//! let parsed = ParsedArgs::parse(&["--verbose", "src", "--format=json"]);
//! assert!(parsed.has_flag("verbose"));
//! assert_eq!(parsed.value("format"), Some("json"));
//! assert_eq!(parsed.positional(), &["src"]);
//! ```

use std::collections::HashMap;

/// 解析后的命令参数。
///
/// 将原始 `&[&str]` 分为三部分：
/// - **位置参数**：不以 `--` 开头的词元
/// - **长标志**：`--verbose`、`--help`（无值）
/// - **长选项**：`--key=value` 或 `--key value`（有值）
///
/// 短标志（`-v`）暂不支持，可后续扩展。
pub struct ParsedArgs<'a> {
    positional: Vec<&'a str>,
    flags: HashMap<&'a str, Option<&'a str>>,
}

impl<'a> ParsedArgs<'a> {
    /// 从原始参数切片解析。
    ///
    /// 规则：
    /// - `--` 单独出现 → 后续所有词元视为位置参数（即使以 `--` 开头）
    /// - `--flag` → 长标志（无值）
    /// - `--flag` → 长标志（无值）
    /// - `--key=value` → 长选项（`=` 分隔）
    /// - `--key value` → 长选项（空格分隔，需通过 `takes_value` 声明）
    /// - 其他 → 位置参数
    ///
    /// 注意：`--key value`（空格分隔）默认不消耗下一个词元，
    /// 需在 `takes_value` 中声明哪些选项接受值。
    /// 这避免了 `--verbose src` 被误解析为 `verbose=src`。
    pub fn parse(raw: &'a [&str]) -> Self {
        Self::parse_with_value_hints(raw, &[])
    }

    /// 解析参数，指定哪些选项接受值。
    ///
    /// `takes_value` 中的名字对应 `--name` 形式的选项；
    /// 若下一个词元不以 `-` 开头，则作为该选项的值消耗。
    ///
    /// ```ignore
    /// let parsed = ParsedArgs::parse_with_value_hints(
    ///     &["--format", "json", "src"],
    ///     &["format"],
    /// );
    /// assert_eq!(parsed.value("format"), Some("json"));
    /// assert_eq!(parsed.positional(), &["src"]);
    /// ```
    pub fn parse_with_value_hints(raw: &'a [&str], takes_value: &[&str]) -> Self {
        let mut positional = Vec::new();
        let mut flags: HashMap<&'a str, Option<&'a str>> = HashMap::new();
        let mut after_double_dash = false;
        let mut i = 0;

        while i < raw.len() {
            let token = raw[i];

            if after_double_dash {
                positional.push(token);
                i += 1;
                continue;
            }

            if token == "--" {
                after_double_dash = true;
                i += 1;
                continue;
            }

            if let Some(rest) = token.strip_prefix("--") {
                if rest.is_empty() {
                    after_double_dash = true;
                    i += 1;
                    continue;
                }

                if let Some(eq_pos) = rest.find('=') {
                    let key = &rest[..eq_pos];
                    let val = &rest[eq_pos + 1..];
                    flags.insert(key, Some(val));
                } else if takes_value.contains(&rest) && i + 1 < raw.len() && !raw[i + 1].starts_with('-') {
                    flags.insert(rest, Some(raw[i + 1]));
                    i += 1;
                } else {
                    flags.insert(rest, None);
                }
                i += 1;
                continue;
            }

            positional.push(token);
            i += 1;
        }

        Self { positional, flags }
    }

    /// 位置参数（非 flag/option 词元）。
    pub fn positional(&self) -> &[&'a str] {
        &self.positional
    }

    /// 第 n 个位置参数（0-based）。
    pub fn get(&self, index: usize) -> Option<&'a str> {
        self.positional.get(index).copied()
    }

    /// 是否包含指定长标志或长选项。
    ///
    /// ```ignore
    /// parsed.has_flag("verbose")  // 匹配 --verbose
    /// parsed.has_flag("format")   // 匹配 --format=json
    /// ```
    pub fn has_flag(&self, name: &str) -> bool {
        self.flags.contains_key(name)
    }

    /// 获取长选项的值。
    ///
    /// - `--key=value` → `Some("value")`
    /// - `--key value` → `Some("value")`
    /// - `--flag`（无值）→ `None`
    /// - 不存在 → `None`
    pub fn value(&self, name: &str) -> Option<&'a str> {
        self.flags.get(name).and_then(|v| *v)
    }

    /// 获取长标志或选项的值，若为无值标志则返回 `Some(flag_name)`。
    ///
    /// 用于区分"不存在"和"存在但无值"。
    pub fn value_or_flag(&self, name: &str) -> Option<Option<&'a str>> {
        self.flags.get(name).map(|v| *v)
    }

    /// 所有长标志/选项名称。
    pub fn flag_names(&self) -> impl Iterator<Item = &str> {
        self.flags.keys().copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positional_only() {
        let p = ParsedArgs::parse(&["foo", "bar"]);
        assert_eq!(p.positional(), &["foo", "bar"]);
        assert!(!p.has_flag("verbose"));
    }

    #[test]
    fn long_flag() {
        let p = ParsedArgs::parse(&["--verbose", "src"]);
        assert!(p.has_flag("verbose"));
        assert!(p.value("verbose").is_none());
        assert_eq!(p.positional(), &["src"]);
    }

    #[test]
    fn long_option_equals() {
        let p = ParsedArgs::parse(&["--format=json", "input"]);
        assert!(p.has_flag("format"));
        assert_eq!(p.value("format"), Some("json"));
        assert_eq!(p.positional(), &["input"]);
    }

    #[test]
    fn long_option_space() {
        let p = ParsedArgs::parse_with_value_hints(&["--format", "json", "input"], &["format"]);
        assert_eq!(p.value("format"), Some("json"));
        assert_eq!(p.positional(), &["input"]);
    }

    #[test]
    fn long_option_space_without_hint() {
        let p = ParsedArgs::parse(&["--format", "json", "input"]);
        assert!(p.has_flag("format"));
        assert!(p.value("format").is_none());
        assert_eq!(p.positional(), &["json", "input"]);
    }

    #[test]
    fn long_option_space_next_is_flag() {
        let p = ParsedArgs::parse(&["--format", "--verbose"]);
        assert!(p.has_flag("format"));
        assert!(p.has_flag("verbose"));
        assert!(p.value("format").is_none());
    }

    #[test]
    fn double_dash_terminates_flags() {
        let p = ParsedArgs::parse(&["--", "--not-a-flag", "arg"]);
        assert_eq!(p.positional(), &["--not-a-flag", "arg"]);
        assert!(!p.has_flag("not-a-flag"));
    }

    #[test]
    fn mixed_positional_and_flags() {
        let p = ParsedArgs::parse(&["src", "--verbose", "--output=dir", "dest"]);
        assert_eq!(p.positional(), &["src", "dest"]);
        assert!(p.has_flag("verbose"));
        assert_eq!(p.value("output"), Some("dir"));
    }

    #[test]
    fn get_positional_by_index() {
        let p = ParsedArgs::parse(&["alpha", "beta", "--flag", "gamma"]);
        assert_eq!(p.get(0), Some("alpha"));
        assert_eq!(p.get(1), Some("beta"));
        assert_eq!(p.get(2), Some("gamma"));
        assert_eq!(p.get(3), None);
    }

    #[test]
    fn value_or_flag_distinguishes_none_vs_no_value() {
        let p = ParsedArgs::parse(&["--flag", "--key=val"]);
        assert_eq!(p.value_or_flag("flag"), Some(None));
        assert_eq!(p.value_or_flag("key"), Some(Some("val")));
        assert_eq!(p.value_or_flag("missing"), None);
    }

    #[test]
    fn empty_input() {
        let p = ParsedArgs::parse(&[]);
        assert!(p.positional().is_empty());
        assert!(!p.has_flag("anything"));
    }

    #[test]
    fn flag_names_iterator() {
        let p = ParsedArgs::parse(&["--alpha", "--beta=val"]);
        let names: Vec<&str> = p.flag_names().collect();
        assert!(names.contains(&"alpha"));
        assert!(names.contains(&"beta"));
    }

    #[test]
    fn equals_in_value() {
        let p = ParsedArgs::parse(&["--expr=a=b"]);
        assert_eq!(p.value("expr"), Some("a=b"));
    }

    #[test]
    fn empty_value_after_equals() {
        let p = ParsedArgs::parse(&["--key="]);
        assert_eq!(p.value("key"), Some(""));
    }
}
