<script setup lang="ts">
// 扩展面板（v0.91）。侧栏「扩展」、Ctrl+Shift+E 共用。
//
// 为什么扩展与技能分两块面板：技能是「这一轮按几步做」，命中才展开；
// 扩展是「一直生效的规矩」，启用即拼进 Agent 的系统提示。
// 扩展落在磁盘上（<data>/extensions/<name>/EXTENSION.md），面板是它的编辑器：
// front matter 写 name / title / when，空一行后是正文（≤ 4000 字）。
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import { invoke, type ExtensionItem } from "../lib/ipc";
import { closeLayer, isTopLayer, openLayer } from "../lib/bus";

const props = defineProps<{ open: boolean }>();
const emit = defineEmits<{ close: [] }>();

const list = ref<ExtensionItem[]>([]);
const q = ref("");
/** 一次只展开一张卡：展开是为了读正文或改它。 */
const openName = ref<string | null>(null);
/** 正在编辑哪一张。编辑时看的是 EXTENSION.md 原文。 */
const editing = ref<string | null>(null);
const draft = ref("");
const creating = ref(false);
const nName = ref("");
const nTitle = ref("");
const nWhen = ref("");
const nBody = ref("");
/** 删掉要按两下：第一下只是问，第二下才真的删。 */
const delAsk = ref<string | null>(null);
const flash = ref("");
const busy = ref(false);
let flashTimer: number | undefined;

function msgOf(e: unknown): string {
  const s = e instanceof Error ? e.message : String(e);
  return s.replace(/^Error:\s*/, "");
}

function say(msg: string): void {
  flash.value = msg;
  window.clearTimeout(flashTimer);
  flashTimer = window.setTimeout(() => (flash.value = ""), 2600);
}

async function load(): Promise<void> {
  try {
    list.value = await invoke<ExtensionItem[]>("ext_list");
  } catch (e) {
    say(msgOf(e));
  }
}

const counts = computed(() => {
  const n = { all: list.value.length, on: 0, off: 0, broken: 0 };
  for (const e of list.value) {
    if (e.error) n.broken += 1;
    else if (e.enabled) n.on += 1;
    else n.off += 1;
  }
  return n;
});

function pass(e: ExtensionItem): boolean {
  const kw = q.value.trim().toLowerCase();
  if (!kw) return true;
  return (e.name + " " + e.title + " " + e.when + " " + e.body).toLowerCase().includes(kw);
}
const shown = computed(() => list.value.filter(pass));
const totalChars = computed(() => list.value.reduce((n, e) => n + (e.enabled && !e.error ? e.chars : 0), 0));

function toggle(e: ExtensionItem): void {
  if (editing.value === e.name) return;
  openName.value = openName.value === e.name ? null : e.name;
  delAsk.value = null;
}

async function setEnabled(e: ExtensionItem, on: boolean): Promise<void> {
  busy.value = true;
  try {
    await invoke("ext_toggle", { name: e.name, on });
    await load();
    say(on ? "「" + e.title + "」启用了 · 下一轮起一直生效" : "「" + e.title + "」停用了 · 不再拼进系统提示");
  } catch (err) {
    say(msgOf(err));
  } finally {
    busy.value = false;
  }
}

function startEdit(e: ExtensionItem): void {
  editing.value = e.name;
  draft.value = e.source;
  openName.value = e.name;
  delAsk.value = null;
}

async function saveEdit(e: ExtensionItem): Promise<void> {
  busy.value = true;
  try {
    await invoke("ext_save", { name: e.name, source: draft.value });
    editing.value = null;
    await load();
    say("保存了 · 下一轮就用新的扩展指令");
  } catch (err) {
    // 解析失败的文案来自后端的 parse()：说清是 front matter 哪一行或正文哪条规矩。
    say(msgOf(err));
  } finally {
    busy.value = false;
  }
}

function startCreate(): void {
  creating.value = true;
  editing.value = null;
  delAsk.value = null;
  nName.value = "";
  nTitle.value = "";
  nWhen.value = "";
  nBody.value = "";
}

async function createExt(): Promise<void> {
  const name = nName.value.trim();
  if (!name) {
    say("先给它一个名字，比如 reply-tone");
    return;
  }
  busy.value = true;
  try {
    const slug = await invoke<string>("ext_create", {
      name,
      title: nTitle.value.trim() || null,
      when: nWhen.value.trim() || null,
      body: nBody.value,
    });
    creating.value = false;
    await load();
    openName.value = typeof slug === "string" && slug ? slug : name;
    say("建好了 · 写进 extensions/ 目录，随时能改");
  } catch (err) {
    say(msgOf(err));
  } finally {
    busy.value = false;
  }
}

async function askRemove(e: ExtensionItem): Promise<void> {
  if (delAsk.value !== e.name) {
    delAsk.value = e.name;
    return;
  }
  busy.value = true;
  try {
    await invoke("ext_remove", { name: e.name });
    if (openName.value === e.name) openName.value = null;
    if (editing.value === e.name) editing.value = null;
    delAsk.value = null;
    await load();
    say("已删掉「" + e.title + "」（" + e.name + "）");
  } catch (err) {
    say(msgOf(err));
  } finally {
    busy.value = false;
  }
}

function onKey(e: KeyboardEvent): void {
  if (e.key !== "Escape") return;
  if (creating.value) {
    creating.value = false;
    return;
  }
  if (editing.value) {
    editing.value = null;
    return;
  }
  if (delAsk.value) {
    delAsk.value = null;
    return;
  }
  if (q.value) {
    q.value = "";
    return;
  }
  // 从别的覆盖层叠上来时，Esc 应该只退这一层（bus 的叠放栈）。
  if (!props.open || !isTopLayer("ext")) return;
  emit("close");
}

watch(
  () => props.open,
  (v) => {
    if (v) {
      openLayer("ext");
      void load();
    } else {
      closeLayer("ext");
      editing.value = null;
      creating.value = false;
      delAsk.value = null;
      openName.value = null;
      q.value = "";
    }
  },
  { immediate: true },
);

onMounted(() => window.addEventListener("keydown", onKey, true));
onUnmounted(() => {
  window.removeEventListener("keydown", onKey, true);
  window.clearTimeout(flashTimer);
});
</script>

<template>
  <div class="ex-scrim" :class="{ on: props.open }" @click="emit('close')" />
  <aside class="ex" :class="{ on: props.open }" aria-label="扩展" :data-ext-open="props.open ? 1 : 0">
    <header class="head">
      <div>
        <b>扩展</b>
        <span>{{ counts.on }} 个生效 · {{ counts.all }} 个扩展 · 启用后拼进 Agent 的系统提示</span>
      </div>
      <button class="x" aria-label="关闭" @click="emit('close')">×</button>
    </header>

    <div class="srch">
      <input v-model="q" data-ext="q" placeholder="搜扩展名、标题、正文…" spellcheck="false" />
    </div>

    <div class="body">
      <div v-if="creating" class="mk" data-ext-form>
        <div class="mkrow">
          <input v-model="nName" data-ext="name" placeholder="名字（小写字母、数字、短横线），如 reply-tone" spellcheck="false" />
          <input v-model="nTitle" data-ext="title" placeholder="标题（可留空），如 回复语气" spellcheck="false" />
        </div>
        <input v-model="nWhen" data-ext="when" placeholder="什么时候用，如「一直生效」" spellcheck="false" />
        <textarea
          v-model="nBody"
          data-ext="body"
          rows="6"
          spellcheck="false"
          placeholder="写一句它要一直帮你做什么：&#10;回复里别用感叹号，别写「操作成功」。"
        />
        <div class="mkacts">
          <button class="primary" data-ext="create" :disabled="busy" @click="createExt">建好</button>
          <button @click="creating = false">取消</button>
          <span>写进 extensions/&lt;name&gt;/EXTENSION.md，之后能直接改</span>
        </div>
      </div>

      <div
        v-for="e in shown"
        :key="e.name"
        class="card"
        :class="{ off: !e.enabled || !!e.error, open: openName === e.name, broken: !!e.error }"
        :data-ext-card="e.name"
        :data-ext-on="e.enabled && !e.error ? 1 : 0"
        :data-ext-broken="e.error ? 1 : 0"
      >
        <button class="top" @click="toggle(e)">
          <span class="orb"><i>⌁</i></span>
          <span class="main">
            <span class="line">
              <span class="name">{{ e.name }}</span>
              <span class="cn">{{ e.title }}</span>
              <i v-if="e.error" class="badge errb">读不出来</i>
              <i v-else-if="!e.enabled" class="badge off">已停用</i>
              <i v-else class="badge custom">已启用</i>
            </span>
            <span class="when">{{ e.when }}</span>
            <span v-if="e.error" class="err">读不出来：{{ e.error }}</span>
            <span class="meta">
              <span v-if="!e.error" class="t-lime">{{ e.chars }} 字</span>
              <span>{{ e.error ? "改好了才会生效" : e.enabled ? "一直生效 · 会拼进系统提示" : "已停用 · 不占提示词" }}</span>
            </span>
          </span>
          <i class="chev">›</i>
        </button>

        <div v-if="openName === e.name" class="detail">
          <template v-if="editing === e.name">
            <div class="sec-h">EXTENSION.md <b>{{ draft.length }} 字符</b></div>
            <textarea v-model="draft" class="md" data-ext="draft" rows="12" spellcheck="false" />
            <div class="acts">
              <button class="primary" data-ext="save" :disabled="busy" @click="saveEdit(e)">保存</button>
              <button @click="editing = null">取消</button>
              <span class="hint">front matter 写 name / title / when，空一行后是正文（≤ 4000 字）</span>
            </div>
          </template>
          <template v-else>
            <div class="sec-h">{{ e.error ? "EXTENSION.md 原文" : "正文" }} <b>{{ e.chars }} 字</b></div>
            <pre class="extbody" :data-ext-body="e.name">{{ e.error ? e.source : e.body || "（正文是空的）" }}</pre>
            <div class="acts">
              <button
                v-if="!e.error"
                class="primary"
                data-ext="toggle"
                :disabled="busy"
                @click="setEnabled(e, !e.enabled)"
              >
                {{ e.enabled ? "停用" : "启用" }}
              </button>
              <button data-ext="edit" :disabled="busy" @click="startEdit(e)">编辑 EXTENSION.md</button>
              <button class="danger" data-ext="del" :disabled="busy" @click="askRemove(e)">
                {{ delAsk === e.name ? "真的删掉？再点一次" : "删掉" }}
              </button>
            </div>
          </template>
        </div>
      </div>

      <div v-if="!shown.length" class="empty">
        <template v-if="counts.all">没有匹配的扩展。</template>
        <template v-else>还没有扩展。<br />扩展 = 一直生效的规矩。写一句「回复里别用感叹号」，每次和 Agent 说话它都记得。</template>
        <br />
        <button class="add" data-ext="new" @click="startCreate">＋ 新建一个扩展</button>
      </div>
    </div>

    <div class="foot">
      <span>{{ counts.all }} 个 · {{ counts.on }} 个启用 · {{ totalChars }} 字在提示词里</span>
      <b>Esc 关闭</b>
      <button class="new" data-ext="new" @click="startCreate">＋ 新建扩展</button>
    </div>

    <transition name="fade">
      <div v-if="flash" class="toast" data-ext-toast role="status">{{ flash }}</div>
    </transition>
  </aside>
</template>

<style scoped>
.ex-scrim {
  position: fixed;
  inset: 0;
  z-index: 68;
  background: var(--scrim);
  backdrop-filter: blur(4px);
  opacity: 0;
  pointer-events: none;
  transition: 0.2s;
}
.ex-scrim.on {
  opacity: 1;
  pointer-events: auto;
}
.ex {
  position: fixed;
  top: 0;
  right: 0;
  bottom: 0;
  width: 580px;
  max-width: 94vw;
  z-index: 69;
  display: flex;
  flex-direction: column;
  background: var(--surface-2);
  border-left: 1px solid rgb(var(--tint-rgb) / 0.1);
  backdrop-filter: blur(34px) saturate(140%);
  transform: translateX(100%);
  transition: transform 0.24s ease;
}
.ex.on {
  transform: none;
  box-shadow: -30px 0 90px var(--shadow-float);
}
.head {
  display: flex;
  align-items: flex-start;
  gap: 10px;
  padding: 17px 18px 13px;
  border-bottom: 1px solid var(--line);
}
.head > div:first-child {
  flex: 1;
  min-width: 0;
}
.head b {
  display: block;
  font-size: 13px;
  font-weight: 600;
}
.head span {
  display: block;
  font-family: var(--mono);
  font-size: 8px;
  color: var(--faint);
  margin-top: 3px;
}
.x {
  width: 28px;
  height: 28px;
  border-radius: 7px;
  display: grid;
  place-items: center;
  color: var(--faint);
  flex: 0 0 auto;
  font-size: 15px;
}
.x:hover {
  background: rgb(var(--tint-rgb) / 0.06);
  color: var(--text);
}
.srch {
  padding: 9px 18px 0;
}
.srch input {
  width: 100%;
  height: 25px;
  padding: 0 8px;
  border: 1px solid var(--line);
  border-radius: 6px;
  background: rgb(var(--tint-rgb) / 0.02);
  color: var(--text);
  font-family: var(--mono);
  font-size: 8.5px;
}
.srch input:focus {
  outline: 0;
  border-color: rgb(var(--lime-rgb) / 0.4);
}
.body {
  flex: 1;
  min-height: 0;
  overflow: auto;
  overscroll-behavior: contain;
  padding: 11px 18px 18px;
  scrollbar-width: thin;
}
.card {
  border: 1px solid var(--line);
  border-radius: 10px;
  background: rgb(var(--tint-rgb) / 0.015);
  margin-bottom: 7px;
  overflow: hidden;
}
.top {
  display: flex;
  gap: 8px;
  align-items: flex-start;
  padding: 10px 11px;
  cursor: pointer;
  width: 100%;
  text-align: left;
}
.top:hover {
  background: rgb(var(--tint-rgb) / 0.025);
}
.card.open .top {
  background: rgb(var(--lime-rgb) / 0.035);
}
.card.off .top {
  opacity: 0.62;
}
.orb {
  width: 20px;
  height: 20px;
  border-radius: 6px;
  display: grid;
  place-items: center;
  background: rgb(var(--cyan-rgb) / 0.07);
  border: 1px solid rgb(var(--cyan-rgb) / 0.18);
  color: var(--cyan-fg);
  flex: 0 0 auto;
  margin-top: 1px;
}
.orb i {
  font-style: normal;
  font-size: 10px;
  line-height: 1;
}
.card.off .orb {
  background: rgb(var(--tint-rgb) / 0.03);
  border-color: var(--line);
  color: var(--faint);
}
.main {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 4px;
}
.line {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
}
.name {
  font-family: var(--mono);
  font-size: 9.5px;
  color: var(--text);
  font-weight: 500;
  white-space: nowrap;
}
.cn {
  font-size: 9.5px;
  color: var(--muted);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.badge {
  font-family: var(--mono);
  font-size: 6.5px;
  padding: 0 3px;
  border-radius: 2px;
  flex: 0 0 auto;
  font-style: normal;
  line-height: 1.5;
}
.badge.custom {
  color: rgb(var(--cyan-rgb) / 0.8);
  border: 1px solid rgb(var(--cyan-rgb) / 0.2);
}
.badge.off {
  color: var(--faint);
  border: 1px solid var(--line);
}
.badge.errb {
  color: rgb(var(--amber-rgb) / 0.85);
  border: 1px solid rgb(var(--amber-rgb) / 0.24);
}
.when {
  font-size: 8.5px;
  color: var(--faint);
  line-height: 1.5;
}
.err {
  font-family: var(--mono);
  font-size: 7.5px;
  color: var(--coral-fg);
  line-height: 1.5;
}
.meta {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
  font-family: var(--mono);
  font-size: 7px;
  color: var(--faint);
}
.meta .t-lime {
  color: rgb(var(--lime-rgb) / 0.7);
}
.chev {
  width: 12px;
  height: 12px;
  color: var(--faint);
  flex: 0 0 auto;
  margin-top: 3px;
  font-style: normal;
  font-size: 13px;
  line-height: 12px;
  transition: transform 0.18s;
}
.card.open .chev {
  transform: rotate(90deg);
  color: var(--accent-fg);
}
.detail {
  padding: 2px 11px 11px 39px;
  border-top: 1px dashed rgb(var(--tint-rgb) / 0.06);
}
.sec-h {
  font-family: var(--mono);
  font-size: 7px;
  color: var(--faint);
  letter-spacing: 0.06em;
  padding: 8px 0 4px;
}
.sec-h b {
  color: var(--muted);
  font-weight: 400;
}
.extbody {
  margin: 0;
  padding: 8px 9px;
  border: 1px solid var(--line);
  border-radius: 7px;
  background: var(--well);
  color: var(--text);
  font-family: var(--font, inherit);
  font-size: 9px;
  line-height: 1.75;
  white-space: pre-wrap;
  word-break: break-word;
}
.acts {
  display: flex;
  gap: 5px;
  padding-top: 9px;
  align-items: center;
  flex-wrap: wrap;
}
.acts button {
  font-size: 8px;
  color: var(--muted);
  border: 1px solid var(--line);
  padding: 2px 7px;
  border-radius: 4px;
}
.acts button:hover {
  color: var(--text);
  border-color: rgb(var(--tint-rgb) / 0.18);
}
.acts button.primary {
  color: var(--accent-fg);
  border-color: rgb(var(--lime-rgb) / 0.26);
  background: rgb(var(--lime-rgb) / 0.06);
}
.acts button.primary:hover {
  background: rgb(var(--lime-rgb) / 0.13);
}
.acts button.danger:hover {
  color: var(--coral-fg);
  border-color: rgb(var(--coral-rgb) / 0.3);
}
.acts button:disabled {
  opacity: 0.45;
}
.acts .hint {
  font-family: var(--mono);
  font-size: 7px;
  color: var(--faint);
  flex: 1;
  min-width: 0;
}
.md {
  width: 100%;
  border: 1px solid var(--line);
  border-radius: 7px;
  background: var(--well);
  color: var(--text);
  font-family: var(--mono);
  font-size: 8.5px;
  line-height: 1.75;
  padding: 8px 9px;
  resize: vertical;
}
.md:focus {
  outline: 0;
  border-color: rgb(var(--lime-rgb) / 0.35);
}
.mk {
  border: 1px dashed rgb(var(--cyan-rgb) / 0.28);
  border-radius: 10px;
  padding: 10px 11px;
  margin-bottom: 7px;
  display: flex;
  flex-direction: column;
  gap: 6px;
  background: rgb(var(--cyan-rgb) / 0.02);
}
.mk input,
.mk textarea {
  width: 100%;
  border: 1px solid var(--line);
  border-radius: 6px;
  background: var(--well);
  color: var(--text);
  font-family: var(--mono);
  font-size: 8.5px;
  padding: 5px 7px;
  resize: vertical;
}
.mk input:focus,
.mk textarea:focus {
  outline: 0;
  border-color: rgb(var(--cyan-rgb) / 0.4);
}
.mkrow {
  display: flex;
  gap: 6px;
}
.mkrow input {
  flex: 1;
  min-width: 0;
}
.mkacts {
  display: flex;
  gap: 5px;
  align-items: center;
}
.mkacts button {
  font-size: 8px;
  color: var(--muted);
  border: 1px solid var(--line);
  padding: 3px 9px;
  border-radius: 4px;
}
.mkacts button.primary {
  color: var(--accent-fg);
  border-color: rgb(var(--lime-rgb) / 0.26);
  background: rgb(var(--lime-rgb) / 0.06);
}
.mkacts button:disabled {
  opacity: 0.45;
}
.mkacts span {
  font-family: var(--mono);
  font-size: 7px;
  color: var(--faint);
}
.empty {
  padding: 26px 4px;
  font-size: 9px;
  color: var(--faint);
  line-height: 1.9;
}
.empty .add {
  margin-top: 6px;
  font-size: 8.5px;
  color: var(--accent-fg);
  border: 1px solid rgb(var(--lime-rgb) / 0.22);
  background: rgb(var(--lime-rgb) / 0.05);
  padding: 3px 9px;
  border-radius: 5px;
}
.foot {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding: 10px 18px;
  border-top: 1px solid var(--line);
  font-family: var(--mono);
  font-size: 7.5px;
  color: var(--faint);
}
.foot b {
  color: var(--muted);
  font-weight: 400;
}
.foot .new {
  font-family: var(--font, inherit);
  font-size: 8px;
  color: var(--muted);
  border: 1px solid var(--line);
  padding: 2px 7px;
  border-radius: 4px;
}
.foot .new:hover {
  color: var(--accent-fg);
  border-color: rgb(var(--lime-rgb) / 0.24);
}
.toast {
  position: absolute;
  left: 18px;
  right: 18px;
  bottom: 48px;
  padding: 7px 11px;
  border-radius: 7px;
  background: var(--surface);
  border: 1px solid rgb(var(--lime-rgb) / 0.18);
  color: var(--text);
  font-size: 8.5px;
  box-shadow: var(--shadow-float);
}
.fade-enter-active,
.fade-leave-active {
  transition: 0.18s;
}
.fade-enter-from,
.fade-leave-to {
  opacity: 0;
}
</style>
