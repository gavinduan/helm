// 驱动「真身」（Tauri 窗口）的 CDP 客户端。
// 为什么不用合成鼠标：这台机器 175% 缩放，SetCursorPos 收逻辑像素、截图是物理像素，
// 系数 1.371 且窗口必须置顶抢焦点——一有别的窗口压上来就点空。
// WebView2 支持 --remote-debugging-port（见 tauri.conf.json 的 additionalBrowserArgs），
// 于是可以直接按选择器派发事件，和 DPI / 焦点 / 遮挡无关。
import { writeFileSync } from "node:fs";

export async function attach(port = 9222, match = "localhost:1420") {
  let page = null;
  for (let i = 0; i < 60; i++) {
    try {
      const res = await fetch(`http://127.0.0.1:${port}/json/list`);
      const list = await res.json();
      const hit = list.find((t) => t.type === "page" && t.webSocketDebuggerUrl && t.url.includes(match));
      if (hit) { page = hit; break; }
    } catch {}
    await new Promise((r) => setTimeout(r, 300));
  }
  if (!page) throw new Error("没找到真身窗口的调试目标（端口 " + port + "）");

  const ws = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((r, j) => { ws.onopen = r; ws.onerror = j; });
  let id = 0;
  const pending = new Map();
  ws.onmessage = (ev) => {
    const m = JSON.parse(ev.data);
    if (m.id && pending.has(m.id)) {
      const { res, rej } = pending.get(m.id);
      pending.delete(m.id);
      m.error ? rej(new Error(m.error.message)) : res(m.result);
    }
  };
  // 每条 CDP 命令都带超时：导航/上下文销毁时有些响应根本不会回来，
  // 没有超时会让整个脚本永久挂住（表现为 node 卡死、连日志都不出）。
  const send = (method, params = {}, timeout = 8000) => new Promise((res, rej) => {
    const mid = ++id;
    const timer = setTimeout(() => {
      pending.delete(mid);
      rej(new Error("CDP 超时：" + method));
    }, timeout);
    pending.set(mid, {
      res: (v) => { clearTimeout(timer); res(v); },
      rej: (e) => { clearTimeout(timer); rej(e); },
    });
    ws.send(JSON.stringify({ id: mid, method, params }));
  });
  await send("Runtime.enable");
  await send("Page.enable");

  const api = {
    send,
    async eval(expr, timeout = 8000, tries = 2) {
      // 页面导航会销毁执行上下文：导航期间发出的 Runtime.evaluate 可能永远
      // 等不到响应。所以带超时 + 重试，免得一个 reload 把整个脚本挂死。
      let lastErr = null;
      for (let i = 0; i < tries; i++) {
        try {
          const r = await Promise.race([
            // send 的超时要跟着 eval 传进来的超时走：用默认 8s 的话，
            // 一个要跑 10s 的命令（比如等 DDE 的 app_launch）会在 8s 处被误判成「CDP 挂了」。
            send("Runtime.evaluate", { expression: expr, awaitPromise: true, returnByValue: true }, timeout),
            new Promise((_, rej) => setTimeout(() => rej(new Error("eval 超时：" + expr.slice(0, 40))), timeout)),
          ]);
          if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description || "eval failed");
          return r.result.value;
        } catch (e) {
          lastErr = e;
          await new Promise((r) => setTimeout(r, 220));
        }
      }
      throw lastErr;
    },

    /** 重新载入页面。导航会把旧的执行上下文销毁，所以载完重连一次 WebSocket。 */
    async reload(settle = 3200) {
      try { await send("Page.navigate", { url: page.url }); } catch {}
      await new Promise((r) => setTimeout(r, settle));
    },
    async waitFor(sel, timeout = 10000) {
      const t0 = Date.now();
      while (Date.now() - t0 < timeout) {
        if (await api.eval(`!!document.querySelector(${JSON.stringify(sel)})`)) return true;
        await new Promise((r) => setTimeout(r, 120));
      }
      throw new Error("等不到元素 " + sel);
    },
    async click(sel, nth = 0) {
      const box = await api.eval(`(() => {
        const el = document.querySelectorAll(${JSON.stringify(sel)})[${nth}];
        if (!el) return null;
        const r = el.getBoundingClientRect();
        return { x: r.x + r.width / 2, y: r.y + r.height / 2, text: (el.textContent || "").trim().slice(0, 24) };
      })()`);
      if (!box) throw new Error("没有元素 " + sel + " #" + nth);
      for (const type of ["mousePressed", "mouseReleased"]) {
        await send("Input.dispatchMouseEvent", { type, x: box.x, y: box.y, button: "left", clickCount: 1 });
      }
      await new Promise((r) => setTimeout(r, 260));
      return box;
    },
    async type(sel, text) {
      await api.click(sel);
      for (const ch of text) {
        await send("Input.dispatchKeyEvent", { type: "keyDown", text: ch, unmodifiedText: ch, key: ch });
        await send("Input.dispatchKeyEvent", { type: "keyUp", key: ch });
      }
      await new Promise((r) => setTimeout(r, 160));
    },
    /** 按一个键。修饰键用 ctrl/shift/alt 传，键名按 CDP 的 KeyboardEvent.key
     *  （'k' / '?' / 'Enter' / 'Escape' / 'ArrowDown'）。 */
    async key(k, mods = {}) {
      const flags = (mods.alt ? 1 : 0) | (mods.ctrl ? 2 : 0) | (mods.shift ? 8 : 0);
      const vk = ({ Enter: 13, Escape: 27, Tab: 9, ArrowUp: 38, ArrowDown: 40, Backspace: 8, " ": 32 })[k] || k.toUpperCase().charCodeAt(0);
      const base = { key: k, code: k.length === 1 ? "Key" + k.toUpperCase() : k, windowsVirtualKeyCode: vk, nativeVirtualKeyCode: vk, modifiers: flags };
      const down = { type: "keyDown", ...base };
      // text 只能是单个字符：给 Escape/Tab 传 "Escape" 会被拒（Invalid 'text' parameter）。
      if (!mods.ctrl && !mods.alt && k.length === 1) down.text = k;
      await send("Input.dispatchKeyEvent", down);
      // keyUp 不能带 text（CDP 会报 Invalid 'text' parameter），要整条不带。
      await send("Input.dispatchKeyEvent", { type: "keyUp", ...base });
      await new Promise((r) => setTimeout(r, 180));
    },
    async enter() {
      await send("Input.dispatchKeyEvent", { type: "keyDown", key: "Enter", code: "Enter", windowsVirtualKeyCode: 13, nativeVirtualKeyCode: 13 });
      await send("Input.dispatchKeyEvent", { type: "keyUp", key: "Enter", code: "Enter", windowsVirtualKeyCode: 13, nativeVirtualKeyCode: 13 });
      await new Promise((r) => setTimeout(r, 240));
    },
    /** 按 CSS 像素矩形裁一张，dpr 自动乘上去。看小字用。 */
    async shotRect(path, rect, dpr = 1) {
      const r = await send("Page.captureScreenshot", {
        format: "png",
        clip: { x: rect.x, y: rect.y, width: rect.width, height: rect.height, scale: dpr },
      });
      writeFileSync(path, Buffer.from(r.data, "base64"));
      return path;
    },
    async shot(path) {
      const r = await send("Page.captureScreenshot", { format: "png", captureBeyondViewport: false });
      writeFileSync(path, Buffer.from(r.data, "base64"));
      return path;
    },
    close() { ws.close(); },
  };
  return api;
}
