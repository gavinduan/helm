import { createApp } from "vue";
import App from "./App.vue";
import Sticker from "./views/Sticker.vue";
import PastePalette from "./views/PastePalette.vue";
import "./styles/tokens.css";
import "./styles/sticker.css";

// 主窗挂 App；桌面贴图窗（v0.42）是独立 WebView，URL 带 ?sticker=<id>，挂 Sticker；
// 快速粘贴面板（v0.46）同样是独立透明小窗，URL 带 ?paste=1，挂 PastePalette。
const params = new URLSearchParams(location.search);
const sticker = params.get("sticker");
if (sticker) {
  document.documentElement.dataset.sticker = "1";
  createApp(Sticker, { id: Number(sticker) }).mount("#app");
} else if (params.get("paste")) {
  document.documentElement.dataset.paste = "1";
  createApp(PastePalette).mount("#app");
} else {
  createApp(App).mount("#app");
}
