import { useEffect, useRef } from "react";
import { Channel, invoke } from "@tauri-apps/api/core";
import { FitAddon } from "@xterm/addon-fit";
import { Terminal } from "@xterm/xterm";
import "@xterm/xterm/css/xterm.css";

type ShellTarget = "windows" | "wsl2";
type PtyEvent =
  | { type: "output"; data: number[] }
  | { type: "exit"; data: number | null }
  | { type: "error"; data: string };

type SpawnResult = { sessionId: string };
type TerminalTab = { id: string; title: string; target: ShellTarget };

const styles = {
  shell: { height: "100vh", display: "flex", flexDirection: "column" as const, background: "#111827", color: "#e5e7eb", fontFamily: "Segoe UI, sans-serif" },
  toolbar: { display: "flex", alignItems: "center", gap: 8, padding: "10px 14px", borderBottom: "1px solid #293548", background: "#172033" },
  brand: { marginRight: "auto", fontWeight: 700, letterSpacing: "0.04em" },
  button: { border: "1px solid #3b4b63", borderRadius: 6, color: "#e5e7eb", background: "#25334a", padding: "7px 11px", cursor: "pointer" },
  tabs: { display: "flex", gap: 2, padding: "6px 10px 0", background: "#111827", overflowX: "auto" as const },
  tab: { display: "flex", alignItems: "center", gap: 10, padding: "8px 11px", border: "1px solid #293548", borderBottom: 0, borderRadius: "6px 6px 0 0", cursor: "pointer", whiteSpace: "nowrap" as const },
  pane: { flex: 1, minHeight: 0, padding: 10, background: "#0b1020" },
};

function TerminalPane({ tab, active }: { tab: TerminalTab; active: boolean }) {
  const hostRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const host = hostRef.current;
    if (!host) return;

    const terminal = new Terminal({
      cursorBlink: true,
      fontFamily: "Cascadia Code, Consolas, monospace",
      fontSize: 13,
      theme: { background: "#0b1020", foreground: "#e5e7eb", cursor: "#7dd3fc" },
    });
    const fit = new FitAddon();
    terminal.loadAddon(fit);
    terminal.open(host);

    let sessionId: string | undefined;
    let disposed = false;
    let resizeTimer: number | undefined;
    const resizePty = () => {
      fit.fit();
      if (sessionId) {
        void invoke("pty_resize", {
          sessionId,
          rows: terminal.rows,
          cols: terminal.cols,
        }).catch((error) => terminal.write(`\r\n[resize failed: ${String(error)}]\r\n`));
      }
    };

    const onData = terminal.onData((input) => {
      if (!sessionId) return;
      const data = Array.from(new TextEncoder().encode(input));
      void invoke("pty_write", { sessionId, data }).catch((error) =>
        terminal.write(`\r\n[write failed: ${String(error)}]\r\n`),
      );
    });

    const observer = new ResizeObserver(() => {
      window.clearTimeout(resizeTimer);
      resizeTimer = window.setTimeout(resizePty, 40);
    });
    observer.observe(host);
    requestAnimationFrame(resizePty);

    const onEvent = new Channel<PtyEvent>();
    onEvent.onmessage = (event) => {
      if (event.type === "output") {
        terminal.write(new Uint8Array(event.data));
      } else if (event.type === "exit") {
        terminal.write(`\r\n[process exited with code ${event.data ?? "unknown"}]\r\n`);
      } else {
        terminal.write(`\r\n[PTY error: ${event.data}]\r\n`);
      }
    };

    void invoke<SpawnResult>("pty_spawn", {
      target: tab.target,
      cwd: null,
      rows: terminal.rows || 24,
      cols: terminal.cols || 80,
      onEvent,
    })
      .then(({ sessionId: id }) => {
        if (disposed) {
          void invoke("pty_kill", { sessionId: id });
          return;
        }
        sessionId = id;
        resizePty();
      })
      .catch((error) => terminal.write(`\r\n[spawn failed: ${String(error)}]\r\n`));

    return () => {
      disposed = true;
      window.clearTimeout(resizeTimer);
      observer.disconnect();
      onData.dispose();
      if (sessionId) void invoke("pty_kill", { sessionId }).catch(() => undefined);
      terminal.dispose();
    };
  }, [tab.id, tab.target]);

  return <div ref={hostRef} style={{ width: "100%", height: "100%", display: active ? "block" : "none" }} />;
}

export default function TerminalWorkspace() {
  const [tabs, setTabs] = React.useState<TerminalTab[]>([]);
  const [activeId, setActiveId] = React.useState<string | null>(null);

  const addTab = (target: ShellTarget) => {
    const id = crypto.randomUUID();
    const label = target === "windows" ? "PowerShell" : "WSL2";
    setTabs((current) => [...current, { id, title: `${label} ${current.filter((tab) => tab.target === target).length + 1}`, target }]);
    setActiveId(id);
  };

  const closeTab = (id: string) => {
    setTabs((current) => {
      const remaining = current.filter((tab) => tab.id !== id);
      if (activeId === id) setActiveId(remaining.at(-1)?.id ?? null);
      return remaining;
    });
  };

  return (
    <main style={styles.shell}>
      <header style={styles.toolbar}>
        <span style={styles.brand}>HELM / TERMINAL</span>
        <button style={styles.button} onClick={() => addTab("windows")}>＋ 新建 PowerShell</button>
        <button style={styles.button} onClick={() => addTab("wsl2")}>＋ 新建 WSL2</button>
      </header>
      <nav style={styles.tabs} aria-label="Terminal tabs">
        {tabs.map((tab) => (
          <div key={tab.id} style={{ ...styles.tab, background: tab.id === activeId ? "#1c2940" : "#111827" }} onClick={() => setActiveId(tab.id)}>
            <span>{tab.title}</span>
            <button
              aria-label={`Close ${tab.title}`}
              onClick={(event) => { event.stopPropagation(); closeTab(tab.id); }}
              style={{ border: 0, color: "#9ca3af", background: "transparent", cursor: "pointer", fontSize: 16 }}
            >×</button>
          </div>
        ))}
      </nav>
      <section style={styles.pane}>
        {tabs.map((tab) => <TerminalPane key={tab.id} tab={tab} active={tab.id === activeId} />)}
        {tabs.length === 0 && <div style={{ color: "#94a3b8", padding: 18 }}>新建一个 PowerShell 或 WSL2 终端开始工作。</div>}
      </section>
    </main>
  );
}

import React from "react";
