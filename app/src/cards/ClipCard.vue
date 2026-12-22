<script setup lang="ts">
// 剪贴板：首屏那一格「刚复制过的东西」。
//
// 三件事：列出最近几条、点一下放回剪贴板、空的时候说清楚为什么空。
// 不在这里做搜索和筛选——那是完整视图的事；首屏只回答「我刚才复制的那条在哪」。
import { computed, onMounted, onUnmounted, ref } from "vue";
import { ago, invoke, onChange, type Clip as ClipItem } from "../lib/ipc";

type Clip = ClipItem;

const emit = defineEmits<{ (e: "open-all"): void }>();

const clips = ref<Clip[]>([]);
const thumbs = ref<Record<number, string>>({});
const loaded = ref(false);
const paused = ref(false);
const flash = ref("");
let flashTimer = 0;

function say(msg: string) {
  flash.value = msg;
  clearTimeout(flashTimer);
  flashTimer = window.setTimeout(() => (flash.value = ""), 2400);
}

async function load(silent = false) {
  try {
    const [list, p] = await Promise.all([
      invoke<Clip[]>("clip_list", { limit: 8 }),
      invoke<boolean>("clip_paused"),
    ]);
    clips.value = list;
    paused.value = p;
    // 图片要单独取 data URL：DB 里只有路径，卡片不碰文件系统。
    for (const c of list) {
      if (c.kind === "image" && !thumbs.value[c.id]) {
        try {
          const url = await invoke<string | null>("clip_image", { id: c.id });
          if (url) thumbs.value[c.id] = url;
        } catch {
          /* 图片文件被清掉了就退成图标，不必打扰用户 */
        }
      }
    }
  } catch (e) {
    say(String(e));
  } finally {
    loaded.value = true;
    void silent;
  }
}

onMounted(async () => {
  await load();
  // 复制完抬头就能看见：不轮询，靠 Rust 侧在采到新条目时推一次。
  unsubscribe = await onChange("clip", () => void load(true));
});
let unsubscribe: (() => void) | null = null;
onUnmounted(() => unsubscribe?.());

// 窗口重新获得焦点时刷新：用户多半是去别的程序复制了东西回来。
// 从别的程序复制完切回来 → 刷新。focus 事件的参数不能漏进 load 的 silent 位。
const onFocus = () => void load(true);
onMounted(() => window.addEventListener("focus", onFocus));
onUnmounted(() => window.removeEventListener("focus", onFocus));

async function copy(c: Clip) {
  try {
    await invoke("clip_copy", { id: c.id });
    say("已放回剪贴板");
  } catch (e) {
    say(String(e));
  }
}

async function pin(c: Clip) {
  try {
    const on = await invoke<boolean>("clip_pin", { id: c.id, on: !c.pinned });
    c.pinned = on;
    say(on ? "已固定，不会被一键清掉" : "已取消固定");
  } catch (e) {
    say(String(e));
  }
}

/** 列表里只放得下几行，剩下的靠「全部」；高度不够时按行数裁。 */
const shown = computed(() => clips.value.slice(0, 4));

/** v0.77 空态动作：真的再读一次库；有新内容就直接出现在上面，没有就告诉人去哪儿复制。 */
async function recheck() {
  await load(true);
  say(
    clips.value.length
      ? `有新东西了 · 收到 ${clips.value.length} 条`
      : "看过了 · 还是空的——去任意地方 Ctrl C 复制一条，切回来就在这儿",
  );
}

function preview(c: Clip): string {
  if (c.kind === "image") return "图片";
  const t = (c.content ?? "").trim();
  if (c.kind === "file") {
    const files = t.split("\n").filter(Boolean);
    const name = files[0]?.split(/[\\/]/).pop() ?? "";
    return files.length > 1 ? `${name} 等 ${files.length} 个文件` : name;
  }
  const first = t.split("\n")[0];
  return first.length > 90 ? first.slice(0, 90) + "…" : first;
}

const LABEL: Record<string, string> = { link: "链接", code: "代码", image: "图片", file: "文件", text: "文本" };
</script>

<template>
  <article class="card">
    <header>
      <h3>剪贴板</h3>
      <span class="count">{{ clips.length }}</span>
      <button class="more" @click="emit('open-all')">全部 →</button>
    </header>

    <div v-if="!loaded" class="rows" />

    <div v-else-if="!clips.length" class="empty" data-empty="clip">
      <b>剪贴板是空的</b>
      <p>复制点东西，它会把重复的收起来。</p>
      <button class="empty-act" type="button" @click="recheck">再看一眼</button>
    </div>

    <ul v-else class="rows">
      <li v-for="c in shown" :key="c.id">
        <button class="clip" :class="{ pin: c.pinned }" :title="c.pinned ? '已固定 · 点一下放回剪贴板' : '点一下放回剪贴板'" @click="copy(c)">
          <span class="ico" :class="c.kind">
            <img v-if="c.kind === 'image' && thumbs[c.id]" :src="thumbs[c.id]" alt="" />
            <svg v-else-if="c.kind === 'link'" viewBox="0 0 24 24"><path d="M10 14a4 4 0 0 0 5.7 0l2.6-2.6a4 4 0 0 0-5.7-5.7L11.4 7" /><path d="M14 10a4 4 0 0 0-5.7 0l-2.6 2.6a4 4 0 0 0 5.7 5.7l1.2-1.3" /></svg>
            <svg v-else-if="c.kind === 'code'" viewBox="0 0 24 24"><path d="m9 8-4 4 4 4M15 8l4 4-4 4" /></svg>
            <svg v-else-if="c.kind === 'file'" viewBox="0 0 24 24"><path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z" /><path d="M14 3v5h5" /></svg>
            <svg v-else viewBox="0 0 24 24"><path d="M5 6h14M5 12h14M5 18h9" /></svg>
          </span>
          <span class="main">
            <b>{{ preview(c) }}</b>
            <span>{{ ago(c.created_at) }}<template v-if="c.pinned"> · 已固定</template></span>
          </span>
        </button>
        <button class="pinbtn" :class="{ on: c.pinned }" :title="c.pinned ? '取消固定' : '固定'" @click.stop="pin(c)">
          <svg viewBox="0 0 24 24"><path d="M12 3v9M12 12l-4 4M12 12l4 4" /><circle cx="12" cy="3" r="1.4" /></svg>
        </button>
        <span class="type">{{ LABEL[c.kind] ?? c.kind }}</span>
      </li>
    </ul>

    <p v-if="flash" class="flash">{{ flash }}</p>
    <p v-else-if="paused" class="foot warn">记录已暂停 · 设置里可以重开</p>
    <p v-else class="foot">点一下放回剪贴板 · 固定住的不参与清理</p>
  </article>
</template>

<style scoped>
.card {
  height: 100%;
  display: flex;
  flex-direction: column;
  padding: 14px 16px 12px;
  border: 1px solid var(--line);
  border-radius: 18px;
  background: var(--panel);
  min-height: 0;
  overflow: hidden;
}
header {
  flex: none;
  display: flex;
  align-items: center;
  gap: 8px;
  padding-bottom: 8px;
}
h3 {
  margin: 0;
  font-size: 11.5px;
  font-weight: 500;
  color: var(--muted);
  letter-spacing: 0.5px;
}
.count {
  font-family: var(--mono);
  font-size: 9px;
  color: var(--faint);
}
.more {
  margin-left: auto;
  font-size: 10px;
  color: var(--faint);
}
.more:hover {
  color: var(--accent-fg);
}

.rows {
  flex: 1;
  min-height: 0;
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 1px;
  overflow: hidden;
}
.rows li {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
  border-radius: 8px;
  transition: background 130ms;
  padding-right: 5px;
}
.rows li:hover {
  background: rgb(var(--tint-rgb) / 0.04);
}
.clip {
  flex: 1;
  display: flex;
  align-items: center;
  gap: 9px;
  padding: 6px 5px;
  min-width: 0;
  text-align: left;
}
.ico {
  width: 27px;
  height: 27px;
  border-radius: 7px;
  display: grid;
  place-items: center;
  background: rgb(var(--tint-rgb) / 0.045);
  color: var(--faint);
  flex: none;
  overflow: hidden;
}
.ico svg {
  width: 13px;
  height: 13px;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.6;
  stroke-linecap: round;
  stroke-linejoin: round;
}
.ico.image {
  background: linear-gradient(135deg, rgb(var(--violet-rgb) / 0.32), rgb(var(--cyan-rgb) / 0.24));
  border: 1px solid rgb(var(--tint-rgb) / 0.08);
}
.ico img {
  width: 100%;
  height: 100%;
  object-fit: cover;
}
.main {
  min-width: 0;
  flex: 1;
}
.main b {
  display: block;
  font-size: 10px;
  font-weight: 500;
  color: var(--muted);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.main span {
  font-family: var(--mono);
  font-size: 8px;
  color: var(--faint);
}
.pinbtn {
  width: 18px;
  height: 18px;
  display: grid;
  place-items: center;
  border-radius: 5px;
  color: var(--faint);
  opacity: 0;
  transition: opacity 130ms, color 130ms;
  flex: none;
}
.rows li:hover .pinbtn,
.pinbtn.on {
  opacity: 1;
}
.pinbtn.on {
  color: var(--accent-fg);
}
.pinbtn:hover {
  color: var(--text);
  background: rgb(var(--tint-rgb) / 0.06);
}
.pinbtn svg {
  width: 11px;
  height: 11px;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.7;
  stroke-linecap: round;
}
.type {
  font-size: 8px;
  color: var(--faint);
  border: 1px solid var(--line);
  padding: 1px 4px;
  border-radius: 3px;
  flex: none;
}
/* v0.77 空态（DESIGN §19.5）：标题 + 解释 + 一个文字链动作；居中偏上，不占满整块卡片。 */
.empty[data-empty] {
  flex: 1;
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  justify-content: flex-start;
  gap: 3px;
  padding: 18px 6px 0;
  color: var(--faint);
}
.empty[data-empty] b {
  font-size: 11.5px;
  font-weight: 500;
  color: var(--text);
}
.empty[data-empty] p {
  margin: 0;
  font-size: 8.5px;
  line-height: 1.6;
  color: var(--faint);
  max-width: 40ch;
}
.empty-act {
  margin-top: 5px;
  padding: 2px 0;
  font-size: 9px;
  color: var(--accent-fg);
  border-bottom: 1px dashed rgb(var(--lime-rgb) / 0.35);
  transition: border-color 130ms, color 130ms;
}
.empty-act:hover {
  border-bottom-color: rgb(var(--lime-rgb) / 0.7);
}
.foot {
  flex: none;
  margin: 8px 0 0;
  font-size: 9px;
  color: var(--faint);
  opacity: 0.8;
}
.foot.warn {
  color: var(--amber-fg);
  opacity: 1;
}
.flash {
  flex: none;
  margin: 8px 0 0;
  font-size: 9.5px;
  color: var(--accent-fg);
}
</style>
