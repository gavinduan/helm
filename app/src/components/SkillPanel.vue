<script setup lang="ts">
// 技能面板（DESIGN §18）。侧栏「技能」、抽屉「全部 N 个 ↗」共用。
//
// 为什么技能要单独一块面板，而不是并进工具面板：
// 工具是「它有哪几只手」，技能是「这几只手按什么顺序配合」——
// 前者按能力分组，后者按场景成篇。混在一列里，用户会分不清
// 自己配的是权限还是流程。
//
// 技能落在磁盘上（<data>/skills/<name>/SKILL.md），面板是它的编辑器：
// 同一个文件，内置与自定义没有区别，区别只在谁先写下来的。
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import { invoke, type SkillItem } from "../lib/ipc";
import { closeLayer, isTopLayer, openAgent, openLayer } from "../lib/bus";

const props = defineProps<{ open: boolean }>();
const emit = defineEmits<{ close: [] }>();

type Filter = "all" | "builtin" | "custom" | "off";

const list = ref<SkillItem[]>([]);
const q = ref("");
const filter = ref<Filter>("all");
/** 一次只展开一张卡：展开是为了看步骤，两张同时展开就没有「当前这张」了。 */
const openName = ref<string | null>(null);
/** 正在编辑的那张。编辑与展开互斥——编辑时看的是 SKILL.md，不是步骤。 */
const editing = ref<string | null>(null);
const draft = ref("");
const creating = ref(false);
const nName = ref("");
const nTitle = ref("");
const nWhen = ref("");
const nTools = ref("");
const nSteps = ref("");
const flash = ref("");
const busy = ref(false);
let flashTimer: number | undefined;

function say(msg: string): void {
  flash.value = msg;
  window.clearTimeout(flashTimer);
  flashTimer = window.setTimeout(() => (flash.value = ""), 2600);
}

async function load(): Promise<void> {
  try {
    list.value = await invoke<SkillItem[]>("skill_list");
  } catch (e) {
    say(String(e));
  }
}

const counts = computed(() => {
  const n = { all: list.value.length, builtin: 0, custom: 0, off: 0 };
  for (const s of list.value) {
    if (s.builtin) n.builtin += 1;
    else n.custom += 1;
    if (!s.enabled) n.off += 1;
  }
  return n;
});

/** 搜索把名字、中文名、触发时机一起算：「什么时候会跑」是找技能时最常用的线索。 */
function pass(s: SkillItem): boolean {
  const kw = q.value.trim().toLowerCase();
  if (kw) {
    const hay = (s.name + " " + s.title + " " + s.when).toLowerCase();
    if (!hay.includes(kw)) return false;
  }
  if (filter.value === "builtin") return s.builtin;
  if (filter.value === "custom") return !s.builtin;
  if (filter.value === "off") return !s.enabled;
  return true;
}

const shown = computed(() => list.value.filter(pass));
const enabledCount = computed(() => list.value.filter((s) => s.enabled).length);

function budget(s: SkillItem): string {
  const k = s.budget_tokens >= 1000 ? Math.round(s.budget_tokens / 1000) + "k" : String(s.budget_tokens);
  return k + " tokens / " + s.budget_time + "s";
}

/** SKILL.md 写的额度比实际执行的小，就得说明白——不然下次有人按上面那个数改，
 *  会发现改了没效果。只在下限真的顶上去的时候出现。 */
function floored(s: SkillItem): boolean {
  return s.budget_stated > 0 && s.budget_tokens > s.budget_stated;
}

/** 卡片上那一行「最近怎么跑过」。展开后能看到具体哪一次，这里只给一句。 */
function recentText(s: SkillItem): string {
  const r = s.recent[0];
  if (!r) return "还没跑过";
  const when = agoWord(r.at);
  const what = r.status === "ok" ? "成功" : r.status === "fail" ? "失败" : "跳过";
  return "最近 " + when + " · " + what;
}

function clock(ms: number): string {
  const d = new Date(ms);
  const p = (n: number) => String(n).padStart(2, "0");
  return p(d.getMonth() + 1) + "." + p(d.getDate()) + " " + p(d.getHours()) + ":" + p(d.getMinutes());
}

function agoWord(ms: number): string {
  const d = Date.now() - ms;
  if (d < 60_000) return "刚刚";
  if (d < 3600_000) return Math.floor(d / 60_000) + " 分钟前";
  if (d < 86400_000) return Math.floor(d / 3600_000) + " 小时前";
  if (d < 172800_000) return "昨天";
  return clock(ms);
}

function toggle(s: SkillItem): void {
  if (editing.value === s.name) return;
  openName.value = openName.value === s.name ? null : s.name;
}

async function setEnabled(s: SkillItem, on: boolean): Promise<void> {
  busy.value = true;
  try {
    await invoke("skill_toggle", { name: s.name, on });
    await load();
    say(on ? "「" + s.title + "」回来了" : "「" + s.title + "」停用了 · 到点也不会跑");
  } catch (e) {
    say(String(e));
  } finally {
    busy.value = false;
  }
}

/** 跑一次 = 关面板 + 开抽屉（DESIGN §18.5）。
 *  面板讲配置、抽屉讲执行，同一次动作不要在两处各长出一份进度。 */
async function runOnce(s: SkillItem): Promise<void> {
  if (!s.enabled) {
    say("先启用它，再跑");
    return;
  }
  busy.value = true;
  try {
    await invoke("skill_run", { name: s.name });
    emit("close");
    openAgent();
  } catch (e) {
    say(String(e));
  } finally {
    busy.value = false;
  }
}

function startEdit(s: SkillItem): void {
  editing.value = s.name;
  draft.value = s.source;
  openName.value = s.name;
}

async function saveEdit(s: SkillItem): Promise<void> {
  busy.value = true;
  try {
    await invoke("skill_save", { name: s.name, source: draft.value });
    editing.value = null;
    await load();
    say("保存了 · 下一轮就用新的步骤");
  } catch (e) {
    // 解析失败的文案来自后端的 parse()：说清是 front matter 哪一行。
    say(String(e));
  } finally {
    busy.value = false;
  }
}

async function createSkill(): Promise<void> {
  const name = nName.value.trim();
  if (!name) {
    say("先给它一个英文名，比如 weekly-digest");
    return;
  }
  busy.value = true;
  try {
    await invoke("skill_create", {
      name,
      title: nTitle.value.trim() || name,
      when: nWhen.value.trim() || "你说一声就跑",
      tools: nTools.value.split(/[,，\s]+/).map((x) => x.trim()).filter(Boolean),
      steps: nSteps.value.split("\n").map((x) => x.trim()).filter(Boolean),
    });
    creating.value = false;
    nName.value = "";
    nTitle.value = "";
    nWhen.value = "";
    nTools.value = "";
    nSteps.value = "";
    await load();
    say("建好了 · 写进 skills/ 目录，随时能改");
  } catch (e) {
    say(String(e));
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
  if (q.value) {
    q.value = "";
    return;
  }
  // 从抽屉点进来时，Esc 应该只退这一层（bus 的叠放栈）。
  if (!props.open || !isTopLayer("skills")) return;
  emit("close");
}

watch(
  () => props.open,
  (v) => {
    if (v) {
      openLayer("skills");
      void load();
    } else {
      closeLayer("skills");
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
  <div class="sk-scrim" :class="{ on: props.open }" @click="emit('close')" />
  <aside class="sk" :class="{ on: props.open }" aria-label="技能">
    <header class="head">
      <div>
        <b>技能</b>
        <span>{{ counts.builtin }} 个内置 · {{ counts.custom }} 个自定义 · 每个技能固定一组工具</span>
      </div>
      <button class="x" aria-label="关闭" @click="emit('close')">×</button>
    </header>

    <div class="filters">
      <button :class="{ on: filter === 'all' }" @click="filter = 'all'">全部 {{ counts.all }}</button>
      <button :class="{ on: filter === 'builtin' }" @click="filter = 'builtin'">内置 {{ counts.builtin }}</button>
      <button :class="{ on: filter === 'custom' }" @click="filter = 'custom'">自定义 {{ counts.custom }}</button>
      <button :class="{ on: filter === 'off' }" @click="filter = 'off'">已停用 {{ counts.off }}</button>
    </div>

    <div class="srch">
      <input v-model="q" placeholder="搜技能、触发时机…" spellcheck="false" />
    </div>

    <div class="body">
      <div v-if="creating" class="mk">
        <div class="mkrow">
          <input v-model="nName" placeholder="英文名，如 weekly-digest" spellcheck="false" />
          <input v-model="nTitle" placeholder="中文名（可留空）" spellcheck="false" />
        </div>
        <input v-model="nWhen" placeholder="什么时候用，如「每周日晚上」" spellcheck="false" />
        <input v-model="nTools" placeholder="工具白名单，逗号分隔，如 today.get, note.search" spellcheck="false" />
        <textarea v-model="nSteps" rows="4" placeholder="一行一步：&#10;读今天待办&#10;挑出被推迟两次的&#10;给下周三个重点" />
        <div class="mkacts">
          <button class="primary" :disabled="busy" @click="createSkill">建好</button>
          <button @click="creating = false">取消</button>
          <span>写进 skills/ 目录，之后能直接改 SKILL.md</span>
        </div>
      </div>

      <div v-for="s in shown" :key="s.name" class="card" :class="{ custom: !s.builtin, off: !s.enabled, open: openName === s.name }">
        <button class="top" @click="toggle(s)">
          <span class="orb">
            <i v-if="s.builtin">✦</i>
            <i v-else>⌁</i>
          </span>
          <span class="main">
            <span class="line">
              <span class="name">{{ s.name }}</span>
              <span class="cn">{{ s.title }}</span>
              <i class="badge" :class="s.builtin ? 'builtin' : 'custom'">{{ s.builtin ? "内置" : "自定义" }}</i>
              <i v-if="!s.enabled" class="badge off">已停用</i>
            </span>
            <span class="when">{{ s.when }}</span>
            <span v-if="s.error" class="err">读不出来：{{ s.error }}</span>
            <span v-else class="tools">
              <code v-for="t in s.tools.slice(0, 4)" :key="t">{{ t }}</code>
              <span v-if="s.tools.length > 4" class="more">+{{ s.tools.length - 4 }}</span>
            </span>
            <span class="meta">
              <span class="t-lime">{{ s.tools.length }} 个工具</span>
              <span class="t-amber">{{ budget(s) }}</span>
              <span>{{ recentText(s) }}</span>
            </span>
          </span>
          <i class="chev">›</i>
        </button>

        <div v-if="openName === s.name" class="detail">
          <template v-if="editing === s.name">
            <div class="sec-h">SKILL.md <b>{{ draft.length }} 字符</b></div>
            <textarea v-model="draft" class="md" rows="12" spellcheck="false" />
            <div class="acts">
              <button class="primary" :disabled="busy" @click="saveEdit(s)">保存</button>
              <button @click="editing = null">取消</button>
              <span class="hint">front matter 写 name / title / when / tools / output / budget，正文一行一步</span>
            </div>
          </template>
          <template v-else>
            <div class="sec-h">步骤 <b>{{ s.steps.length }} 步</b></div>
            <div v-for="(st, i) in s.steps" :key="i" class="step"><i>{{ i + 1 }}</i><span>{{ st }}</span></div>
            <div class="out"><b>输出</b><span>{{ s.output || "一份结论" }}</span></div>
            <div v-if="floored(s)" class="floor">
              SKILL.md 写的是 {{ s.budget_stated >= 1000 ? Math.round(s.budget_stated / 1000) + "k" : s.budget_stated }}，
              实际按 {{ budget(s) }} 发——token 是每轮整段重发累加的，额度比步数还小就一定会半途而废。
            </div>
            <div class="sec-h">最近 <b>{{ s.recent.length }} 次</b></div>
            <div v-if="!s.recent.length" class="none">还没按这个技能跑过。点下面「跑一次」。</div>
            <div v-for="(r, i) in s.recent" :key="i" class="hist">
              <b :title="clock(r.at)">{{ agoWord(r.at) }}</b>
              <span :class="r.status === 'ok' ? 'ok' : 'skip'">{{ r.status === "ok" ? "成功" : r.status === "fail" ? "失败" : "跳过" }}</span>
              <span>{{ r.summary }}</span>
            </div>
            <div class="acts">
              <button class="primary" :disabled="busy || !s.enabled" @click="runOnce(s)">跑一次</button>
              <button @click="startEdit(s)">编辑 SKILL.md</button>
              <button :disabled="busy" @click="setEnabled(s, !s.enabled)">{{ s.enabled ? "停用" : "启用" }}</button>
            </div>
          </template>
        </div>
      </div>

      <div v-if="!shown.length" class="empty">
        没有匹配的技能。<br />
        技能 = 固定工具 + 固定步骤。写一个，它就从「随手做」变成「每次都这么做」。
        <button class="add" @click="creating = true">＋ 新建一个</button>
      </div>
    </div>

    <div class="foot">
      <span>{{ counts.all }} 个 · {{ enabledCount }} 个启用 · 命中才展开正文 · 工具白名单随技能加载</span>
      <b>Esc 关闭</b>
      <button class="new" @click="creating = true">＋ 新建技能</button>
    </div>

    <transition name="fade">
      <div v-if="flash" class="toast">{{ flash }}</div>
    </transition>
  </aside>
</template>

<style scoped>
.sk-scrim {
  position: fixed;
  inset: 0;
  z-index: 66;
  background: var(--scrim);
  backdrop-filter: blur(4px);
  opacity: 0;
  pointer-events: none;
  transition: 0.2s;
}
.sk-scrim.on {
  opacity: 1;
  pointer-events: auto;
}
.sk {
  position: fixed;
  top: 0;
  right: 0;
  bottom: 0;
  width: 580px;
  max-width: 94vw;
  z-index: 67;
  display: flex;
  flex-direction: column;
  background: var(--surface-2);
  border-left: 1px solid rgb(var(--tint-rgb) / 0.1);
  backdrop-filter: blur(34px) saturate(140%);
  transform: translateX(100%);
  transition: transform 0.24s ease;
}
.sk.on {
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
.filters {
  display: flex;
  gap: 4px;
  padding: 9px 18px;
  border-bottom: 1px solid rgb(var(--tint-rgb) / 0.05);
}
.filters button {
  font-size: 8.5px;
  color: var(--faint);
  border: 1px solid var(--line);
  padding: 3px 7px;
  border-radius: 5px;
}
.filters button:hover {
  color: var(--muted);
}
.filters button.on {
  color: var(--accent-fg);
  border-color: rgb(var(--lime-rgb) / 0.28);
  background: rgb(var(--lime-rgb) / 0.07);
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
  background: rgb(var(--lime-rgb) / 0.08);
  border: 1px solid rgb(var(--lime-rgb) / 0.18);
  color: var(--accent-fg);
  flex: 0 0 auto;
  margin-top: 1px;
}
.orb i {
  font-style: normal;
  font-size: 10px;
  line-height: 1;
}
.card.custom .orb {
  background: rgb(var(--cyan-rgb) / 0.07);
  border-color: rgb(var(--cyan-rgb) / 0.18);
  color: var(--cyan-fg);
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
.badge.builtin {
  color: rgb(var(--lime-rgb) / 0.8);
  border: 1px solid rgb(var(--lime-rgb) / 0.2);
}
.badge.custom {
  color: rgb(var(--cyan-rgb) / 0.8);
  border: 1px solid rgb(var(--cyan-rgb) / 0.2);
}
.badge.off {
  color: var(--faint);
  border: 1px solid var(--line);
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
.tools {
  display: flex;
  flex-wrap: wrap;
  gap: 3px;
}
.tools code {
  font-family: var(--mono);
  font-size: 7px;
  color: rgb(var(--cyan-rgb) / 0.85);
  border: 1px solid rgb(var(--cyan-rgb) / 0.14);
  background: rgb(var(--cyan-rgb) / 0.04);
  padding: 1px 4px;
  border-radius: 3px;
}
.tools .more {
  font-family: var(--mono);
  font-size: 7px;
  color: var(--faint);
  padding: 1px 2px;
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
.meta .t-amber {
  color: rgb(var(--amber-rgb) / 0.75);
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
.step {
  display: flex;
  gap: 7px;
  font-size: 9px;
  line-height: 1.65;
  color: var(--muted);
  padding: 1px 0;
}
.step i {
  font-family: var(--mono);
  font-size: 7px;
  color: rgb(var(--lime-rgb) / 0.7);
  flex: 0 0 12px;
  font-style: normal;
  padding-top: 2px;
}
.floor {
  margin: 2px 0 8px;
  font-family: var(--mono);
  font-size: 7px;
  line-height: 1.6;
  color: var(--faint);
}
.out {
  display: flex;
  gap: 7px;
  font-size: 8.5px;
  color: var(--muted);
  line-height: 1.6;
  padding: 7px 0 0;
  margin-top: 6px;
  border-top: 1px solid rgb(var(--tint-rgb) / 0.05);
}
.out b {
  font-family: var(--mono);
  font-size: 7px;
  color: var(--amber-fg);
  font-weight: 400;
  flex: 0 0 22px;
  padding-top: 2px;
}
.hist {
  display: flex;
  gap: 7px;
  font-family: var(--mono);
  font-size: 7.5px;
  color: var(--faint);
  padding: 3px 0;
  line-height: 1.5;
}
.hist span:last-child {
  flex: 1;
  min-width: 0;
}
.hist b {
  color: var(--amber-fg);
  font-weight: 400;
  flex: 0 0 auto;
  white-space: nowrap;
  padding-top: 1px;
}
.hist .ok {
  color: rgb(var(--lime-rgb) / 0.75);
}
.hist .skip {
  color: rgb(var(--amber-rgb) / 0.75);
}
.none {
  font-size: 8.5px;
  color: var(--faint);
  padding: 3px 0 5px;
  line-height: 1.7;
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
.acts button:disabled {
  opacity: 0.45;
  cursor: default;
}
.acts .hint {
  font-family: var(--mono);
  font-size: 7px;
  color: var(--faint);
  flex: 1;
  min-width: 0;
  text-align: right;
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
  margin-bottom: 9px;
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
  margin-top: 10px;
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
  box-shadow:  var(--shadow-float);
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
