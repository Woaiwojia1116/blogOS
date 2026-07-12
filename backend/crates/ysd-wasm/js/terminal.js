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
    output.appendChild(div);
    while (output.children.length > MAX_OUTPUT_LINES) {
      output.removeChild(output.firstChild);
    }
    scrollToBottom();
  }

  function scrollToBottom() {
    output.scrollTop = output.scrollHeight;
  }

  function renderPrompt() {
    prompt.textContent = shell ? `ysd@blog:${shell.cwd}$ ` : "🌸 loading… ";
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
        addLine("🌸 Goodbye from ysd's Knowledge OS.", "dim");
        input.disabled = true;
        return;
      }
      if (result.clear) {
        output.innerHTML = "";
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

      output.innerHTML = output.querySelector(".banner")?.outerHTML || "";
      renderPrompt();
      return;
    }
    output.innerHTML =
      '<div class="output-line dim">🌸 Loading ysd engine…</div>' +
      (output.querySelector(".banner")?.outerHTML || "");
    requestAnimationFrame(boot);
  }

  window.addEventListener("load", boot);
})();
