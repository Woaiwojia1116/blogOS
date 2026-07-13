/* ============================================================
 * terminal.js — Pure JS terminal UI (Phase 2 WASM).
 *
 * 后端 = window.WasmShell（由 WASM 注入）。API：
 *   new WasmShell(home, (url) => void)   // 第二个参数 = OpenExternal 回调
 *   shell.run_command(str) -> { output, lines: [{text,cls}], clear, exit }
 *   shell.cwd                           // getter
 *
 * lines[].cls 值由 Rust 端 classify_line() 产出：
 *   "error" | "success" | "warning" | "dim" | ""
 * JS 侧不再猜测行类型，直接使用 cls 字段。
 * ============================================================ */

(function () {
  "use strict";

  let shell = null;

  const output = document.getElementById("output");
  const input = document.getElementById("input");
  const form = document.getElementById("input-line");
  const prompt = document.getElementById("prompt");

  const MAX_OUTPUT_LINES = 5000;

  function addLine(text, cls) {
    const div = document.createElement("div");
    div.className = "output-line" + (cls ? " " + cls : "");
    div.textContent = text;
    output.insertBefore(div, form);
    trimAndScroll();
  }

  // 注入预渲染 HTML（如带头像的友链卡片）。目前仅 FriendCard 走此通道。
  function addHtml(html) {
    const div = document.createElement("div");
    div.className = "output-line output-html";
    div.innerHTML = html;
    output.insertBefore(div, form);
    trimAndScroll();
  }

  function trimAndScroll() {
    while (output.children.length > MAX_OUTPUT_LINES + 1) {
      const first = output.firstChild;
      if (first && first !== form) {
        output.removeChild(first);
      } else {
        break;
      }
    }
    scrollToBottom();
  }

  function scrollToBottom() {
    output.scrollTop = output.scrollHeight;
  }

  function renderPrompt() {
    prompt.textContent = shell ? `ysd@blog:${shell.cwd}$ ` : "\u{1F338} loading\u2026 ";
  }

  // ── exit 满屏樱花 ──────────────────────────────────────────────────────
  function showExitScreen() {
    const overlay = document.createElement("div");
    overlay.id = "exit-screen";
    overlay.innerHTML = `
      <div class="exit-inner">
        <pre class="exit-banner">
  \u2554\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2557
  \u2551   \u{1F338}  ysd-blog Knowledge OS  \u{1F338}          \u2551
  \u2551   \u2014 session closed \u2014                    \u2551
  \u255A\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u255D</pre>
        <p class="exit-hint">You may now close this tab.</p>
        <div class="exit-sakura" aria-hidden="true"></div>
      </div>`;
    document.body.appendChild(overlay);
    document.getElementById("app").style.display = "none";
    input.disabled = true;
    form.style.display = "none";
    spawnSakura(overlay.querySelector(".exit-sakura"));
  }

  function spawnSakura(container) {
    const PETALS = 28;
    for (let i = 0; i < PETALS; i++) {
      const p = document.createElement("span");
      p.className = "petal";
      p.style.left = Math.random() * 100 + "%";
      p.style.animationDuration = 4 + Math.random() * 5 + "s";
      p.style.animationDelay = Math.random() * 4 + "s";
      p.style.fontSize = 12 + Math.random() * 16 + "px";
      p.textContent = "\u{1F338}";
      container.appendChild(p);
    }
  }

  function executeCommand(line) {
    addLine(`${prompt.textContent}${line}`, "dim");
    if (line.trim()) {
      history.push(line);
      historyIdx = history.length;
    }

    if (!shell) {
      addLine("Error: shell not initialized. Please reload the page.", "error");
      return;
    }

    try {
      const result = shell.run_command(line);

      if (!result || typeof result !== "object") {
        addLine("Error: command returned invalid result (type=" + typeof result + ")", "error");
        console.error("[terminal] run_command returned non-object:", result);
        renderPrompt();
        return;
      }

      if (result.exit) {
        showExitScreen();
        return;
      }
      if (result.clear) {
        while (output.firstChild && output.firstChild !== form) {
          output.removeChild(output.firstChild);
        }
        renderPrompt();
        return;
      }
      // 预渲染 HTML 优先（如带头像的友链卡片）—— 整块注入，不走逐行文本。
      if (result.html) {
        addHtml(result.html);
        renderPrompt();
        return;
      }

      if (result.lines && result.lines.length > 0) {
        for (const line of result.lines) {
          addLine(line.text, line.cls || null);
        }
      } else if (result.output) {
        for (const l of result.output.split("\n")) {
          addLine(l, null);
        }
      }
      renderPrompt();
    } catch (e) {
      addLine(`Error: ${e.message || e}`, "error");
      console.error("[terminal] executeCommand exception:", e);
    }
  }

  const history = [];
  let historyIdx = -1;

  function getWasmShellClass() {
    if (window.WasmShell) return window.WasmShell;
    if (window.wasmBindings && window.wasmBindings.WasmShell) {
      return window.wasmBindings.WasmShell;
    }
    return null;
  }

  function boot() {
    const ShellClass = getWasmShellClass();
    if (ShellClass) {
      try {
        shell = new ShellClass(
          "/home/ysd",
          (url) => window.open(url, "_blank", "noopener,noreferrer")
        );
      } catch (e) {
        addLine(`Error: Failed to initialize shell: ${e.message || e}`, "error");
        console.error("[terminal] WasmShell constructor failed:", e);
        return;
      }

      form.addEventListener("submit", (e) => {
        e.preventDefault();
        const value = input.value;
        input.value = "";
        executeCommand(value);
      });
      input.addEventListener("keydown", (e) => {
        if (e.key === "ArrowUp") {
          e.preventDefault();
          if (history.length === 0) return;
          historyIdx = Math.max(0, historyIdx - 1);
          input.value = history[historyIdx];
        } else if (e.key === "ArrowDown") {
          e.preventDefault();
          if (history.length === 0) return;
          historyIdx = Math.min(history.length, historyIdx + 1);
          input.value = historyIdx === history.length ? "" : history[historyIdx];
        }
      });
      document.querySelector(".terminal").addEventListener("click", () => input.focus());

      while (output.firstChild && output.firstChild !== form) {
        output.removeChild(output.firstChild);
      }
      addLine("\u2554\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2557", "banner");
      addLine("\u2551   ysd-blog Knowledge OS v0.1.0           \u2551", "banner");
      addLine("\u2551   Type 'help' for commands.              \u2551", "banner");
      addLine("\u255A\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u2550\u255D", "banner");
      renderPrompt();
      input.focus();
      return;
    }
    addLine("\u{1F338} Loading ysd engine\u2026", "dim");
    requestAnimationFrame(boot);
  }

  window.addEventListener("load", boot);
})();
