<script setup lang="ts">
// 首次引导（DESIGN §19 / ARCHITECTURE §17）。
//
// 它不是一个全屏向导，是浮在首屏上的一层浮窗——背后就是它将要变成的样子。
// 四步都能跳过，每一步的答案即时落库：跳出不回滚，第 1 步填的 Key 不该白填。
//
// 三处故意的克制：
// 1. 不点 ×（只有「跳过，先用空白」）——退出只有一条路，用户不会误关。
// 2. 「下一步」不是校验门：没测过 Key 也能走。引导是降低第一次失败率的，
//    不是拦住用户的；真没连上时首屏顶栏会挂一颗胶囊（§19.7）。
// 3. 第 3 步的记忆预览就是最终写入的字符串——所见即所写。
import { computed, onMounted, onUnmounted, ref } from "vue";
import { invoke, type MemoryItem, type ModelCfgState, type ModelTestResult } from "../lib/ipc";
import { DEFAULT_LAYOUT, loadLayout, saveLayout, type Layout } from "../lib/layout";
import { bumpLayout, bumpModel } from "../lib/bus";

const props = defineProps<{ start?: number }>();
const emit = defineEmits<{ done: [action: string] }>();

// v0.77：start 允许从指定的一步开始（抽屉记忆空态的「去补三条」直接落到第 3 步，即索引 2）。
const step = ref(Math.min(3, Math.max(0, props.start ?? 0)));
const busy = ref(false);
const err = ref("");

const STEPS = [
  { n: "01", t: "接上模型", s: "它不自带模型" },
  { n: "02", t: "选择要开的模块", s: "首屏只放你真会看的" },
  { n: "03", t: "让它认识你", s: "三条核心记忆" },
  { n: "04", t: "就绪", s: "第一次先做什么" },
];

// ── 第 1 步：模型 ──────────────────────────────────────────────
const PROVIDERS = [
  { key: "deepseek", name: "DeepSeek", note: "官方 API，国内直连", base: "https://api.deepseek.com", model: "deepseek-chat" },
  { key: "openai", name: "OpenAI", note: "需代理", base: "https://api.openai.com/v1", model: "gpt-4o-mini" },
  { key: "ollama", name: "本地 Ollama", note: "不联网，慢一点", base: "http://127.0.0.1:11434/v1", model: "qwen2.5" },
  { key: "custom", name: "自定义端点", note: "任何 OpenAI 兼容", base: "", model: "" },
];

const cfg = ref<ModelCfgState | null>(null);
const provider = ref("deepseek");
const baseUrl = ref("https://api.deepseek.com");
const modelName = ref("deepseek-chat");
const apiKey = ref("");
const showKey = ref(false);
const testing = ref(false);
const result = ref<ModelTestResult | null>(null);

function pickProvider(p: (typeof PROVIDERS)[number]) {
  provider.value = p.key;
  if (p.base) baseUrl.value = p.base;
  if (p.model) modelName.value = p.model;
  // 换了服务商，上一次的测试结果就不作数了——留着会让人以为已经测过这一家。
  result.value = null;
}

async function saveModel() {
  cfg.value = await invoke<ModelCfgState>("model_set", {
    provider: provider.value,
    base_url: baseUrl.value,
    model: modelName.value,
    // 没动过 Key 就传 null：null 表示「不动已有的」，空串表示「清掉」。
    api_key: apiKey.value ? apiKey.value : null,
  });
  apiKey.value = "";
  // v0.77：测通/保存后让标题栏的胶囊立刻复读（否则要等 60 秒轮询才从「未连接」变成模型名）。
  bumpModel();
}

async function testModel() {
  if (testing.value) return;
  testing.value = true;
  err.value = "";
  try {
    await saveModel();
    result.value = await invoke<ModelTestResult>("model_test");
  } catch (e) {
    // 失败要落在测试块里，而不是底栏那行小字——用户的眼睛在按钮旁边。
    // 底栏是「下一步会怎样」的位置，不该临时长出一条错误。
    const msg = String(e).replace(/^Error:\s*/, "");
    // v0.77：命令本身抛出时按错误文本归类——超时不冒充「Key 不对」。
    const kind = /timed out|timeout|超时/i.test(msg) ? "timeout" : "unknown";
    result.value = {
      ok: false,
      latency_ms: 0,
      supports_tools: false,
      error_kind: kind,
      message: msg,
    };
  } finally {
    testing.value = false;
    // v0.77：测完把结果（last_ok）同步给标题栏胶囊——之前只在保存时 bump 了一次，
    // 那次 bump 时 model_test 还没跑，胶囊读到的仍是旧的「未连接」。
    bumpModel();
  }
}

/** v0.77：测试块失败态的标题按 error_kind 给（DESIGN §19.3）——
 *  具体原因 + 下一步动作，不把 401 也说成「没测通」。message 是后端翻译好的人话。 */
function failTitle(kind: ModelTestResult["error_kind"]): string {
  switch (kind) {
    case "auth":
      return "401 · Key 不对或已过期";
    case "not_found":
      return "404 · 地址或模型名不对";
    case "rate":
      return "429 · 被限流了";
    case "server":
      return "服务商出错了";
    case "unreachable":
      return "连不上";
    case "tls":
      return "证书没过";
    case "timeout":
      return "超时 · 对面 15 秒没回话";
    default:
      return "没测通";
  }
}

// ── 第 2 步：模块 ──────────────────────────────────────────────
const MODS = [
  { id: "clock", name: "时钟", desc: "时间、日期、今年的进度", span: "5 列" },
  { id: "today", name: "今天", desc: "今天要做的三件事", span: "4 列" },
  { id: "side", name: "系统 · 天气", desc: "CPU / 内存 / 天气 / 日照", span: "3 列" },
  { id: "notes", name: "速记 · 待办", desc: "想到什么先记下来", span: "3 列" },
  { id: "launcher", name: "速达", desc: "常用应用点一下就开", span: "5 列" },
  { id: "ai", name: "Agent", desc: "说一句话，它去做", span: "4 列" },
  { id: "clipboard", name: "剪贴板", desc: "复制过的东西留着", span: "3 列" },
  { id: "calendar", name: "日历", desc: "这周还剩什么", span: "6 列" },
  { id: "focus", name: "专注", desc: "25 分钟一轮", span: "模式卡" },
];
const ANCHORS = ["clock", "ai"];
const layout = ref<Layout>({ version: 1, cards: DEFAULT_LAYOUT.cards.map((c) => ({ ...c })) });
const hidden = ref<Set<string>>(new Set());

function isOn(id: string) {
  return !hidden.value.has(id);
}
function toggleMod(id: string) {
  if (ANCHORS.includes(id)) {
    err.value = "时钟与 Agent 是首屏的锚，不能关";
    setTimeout(() => (err.value = ""), 2200);
    return;
  }
  const s = new Set(hidden.value);
  if (s.has(id)) s.delete(id);
  else s.add(id);
  hidden.value = s;
}
const onCount = computed(() => MODS.filter((m) => isOn(m.id)).length);
const combo = computed(() =>
  MODS.filter((m) => isOn(m.id) && m.id !== "focus")
    .slice(0, 3)
    .map((m) => {
      const c = layout.value.cards.find((x) => x.id === m.id);
      return c ? m.name + " " + c.span : m.name;
    })
    .join(" + "),
);

// ── 第 3 步：记忆 ──────────────────────────────────────────────
const hours = ref("上午");
const project = ref("");
const proactive = ref("每天最多 3 次");
// v0.77：重跑引导时按当前核心记忆回显；旧值不在预设里也要留着（不悄悄改掉用户的数据）。
const HOUR_OPTS = ref(["上午", "下午", "晚上", "不固定"]);
const PRO_OPTS = ref(["每天最多 3 次", "只在早晚", "随时可以", "别主动找我"]);

// 预览必须是最终写入的那句话，不能「这里给人看、写进去是另一句」。
const memPairs = computed<[string, string][]>(() => {
  const out: [string, string][] = [["deep_hours", hours.value]];
  if (project.value.trim()) out.push(["project", project.value.trim()]);
  out.push(["proactive_limit", proactive.value]);
  return out;
});

// ── 第 4 步：就绪 ──────────────────────────────────────────────
const action = ref("plan");

const sumModel = computed(() => {
  const name = PROVIDERS.find((p) => p.key === provider.value)?.name ?? provider.value;
  const m = modelName.value || "未填模型名";
  const state = result.value
    ? result.value.ok
      ? "已连通 · " + result.value.latency_ms + " ms"
      : "未验证通过"
    : "未验证";
  return name + " · " + m + " · " + state;
});
const sumModules = computed(() => onCount.value + " 个模块 · 之后可在「布局」里改");
const sumMemory = computed(() => memPairs.value.length + " 条核心记忆已就绪");
const sumPerm = "默认：读自动 · 写询问 · 高风险必问";

// ── 流程 ──────────────────────────────────────────────────────
async function step2Commit() {
  const s = new Set(hidden.value);
  const next: Layout = {
    version: 1,
    cards: layout.value.cards.map((c) => ({ ...c, hidden: s.has(c.id) })),
  };
  await saveLayout(next);
  // v0.77：布局在别处改了 → 常驻的 BoardView 要重新读一遍（引导时它只在 onMounted 读过一次）。
  bumpLayout();
}

async function step3Commit() {
  await invoke("memory_put_core", { pairs: memPairs.value, source: "onboarding" });
}

async function next() {
  if (busy.value) return;
  busy.value = true;
  err.value = "";
  try {
    if (step.value === 0) await saveModel();
    if (step.value === 1) {
      await step2Commit();
      // 第 2 步与布局编辑器共用 layout，两处永远一致（单一事实来源）。
      prefsLoaded();
    }
    if (step.value === 2) await step3Commit();
    if (step.value === 3) {
      await finish(action.value);
      return;
    }
    step.value += 1;
  } catch (e) {
    err.value = String(e);
  } finally {
    busy.value = false;
  }
}

function prefsLoaded() {
  // 布局变了，首屏要跟上；App 里靠 setting 的重新读取完成，这里只做一个空钩子
  // 便于将来加「即时预览」。现在保持简单。
}

async function finish(act: string) {
  // 只有真的走到了最后一步才写 onboarded_at；跳过走 skip()。
  await invoke("setting_set", { key: "onboarded_at", value: String(Date.now()) });
  await invoke("setting_set", { key: "onboard_action", value: act });
  emit("done", act);
}

async function skip() {
  if (busy.value) return;
  busy.value = true;
  try {
    // 前面几步的答案已经落库了，这里只补一个「跳过了」的痕迹。
    await invoke("setting_set", { key: "onboarded_at", value: String(Date.now()) });
    await invoke("setting_set", { key: "onboarded_skipped", value: "1" });
    emit("done", "skip");
  } finally {
    busy.value = false;
  }
}

/** 左栏「已完成那一步」的摘要。它必须来自真实状态，不能是写死的完成语：
 *  用户回来重跑引导时，看到的是「上次填的是什么」，而不是「已完成」。 */
function doneSummary(i: number): string {
  if (i === 0) {
    const p = PROVIDERS.find((x) => x.key === provider.value)?.name ?? provider.value;
    return p + " · " + (modelName.value || "未填模型");
  }
  if (i === 1) return onCount.value + " 个模块";
  if (i === 2) return memPairs.value.length + " 条记忆";
  return action.value === "plan" ? "先规划今天" : action.value === "clips" ? "先整理剪贴板" : "先自己看看";
}

const hint = computed(() => {
  if (step.value === 0) return "Key 进系统凭据管理器（Windows 凭据管理器 / macOS 钥匙串 / Linux keyutils），不写明文配置文件。";
  if (step.value === 3) return "跳过也不会影响默认值，设置 → 通用 可以重跑引导。";
  return "随时能用右上角「跳过，先用空白」。";
});

/** v0.77：Esc = 关闭（视为跳过）（DESIGN §19.1）。捕获期处理，别让底下的设置/抽屉也收到这一次 Esc。 */
function onEsc(e: KeyboardEvent) {
  if (e.key !== "Escape") return;
  e.preventDefault();
  e.stopPropagation();
  if (!busy.value) void skip();
}

onMounted(async () => {
  window.addEventListener("keydown", onEsc, true);
  try {
    cfg.value = await invoke<ModelCfgState>("model_get");
    if (cfg.value.provider) provider.value = cfg.value.provider;
    if (cfg.value.base_url) baseUrl.value = cfg.value.base_url;
    if (cfg.value.model) modelName.value = cfg.value.model;
    cfg.value.has_key = cfg.value.has_key;
  } catch {
    // 读不到就当第一次：默认值本身是可用的。
  }
  const l = await loadLayout();
  layout.value = l;
  hidden.value = new Set(l.cards.filter((c) => c.hidden).map((c) => c.id));
  // v0.77：重跑引导预填第 3 步——回显当前三条核心记忆（ARCHITECTURE §17.4：不清数据）。
  try {
    const mems = await invoke<MemoryItem[]>("memory_list");
    const core = new Map(mems.filter((m) => m.layer === "core").map((m) => [m.key, m.value]));
    const h = core.get("deep_hours");
    if (h) {
      if (!HOUR_OPTS.value.includes(h)) HOUR_OPTS.value.push(h);
      hours.value = h;
    }
    const p = core.get("project");
    if (p) project.value = p;
    const pr = core.get("proactive_limit");
    if (pr) {
      if (!PRO_OPTS.value.includes(pr)) PRO_OPTS.value.push(pr);
      proactive.value = pr;
    }
  } catch {
    // 读不到就按默认：重跑引导不该因为记忆读取失败而打不开。
  }
});

onUnmounted(() => {
  window.removeEventListener("keydown", onEsc, true);
});
</script>

<template>
  <div class="scrim">
    <div class="win">
      <!-- 左栏：进度。三步小字固定在左下角，不随步骤变化——这三行是定心丸。 -->
      <aside class="rail">
        <div class="brand"><span class="logo">H</span><span class="bt">HELM</span></div>
        <div class="sub">FIRST RUN · 4 STEPS</div>
        <ol class="steps">
          <li v-for="(s, i) in STEPS" :key="s.n" :class="{ cur: i === step, done: i < step }">
            <span class="no">{{ i < step ? "✓" : s.n }}</span>
            <span class="tx">
              <b>{{ s.t }}</b>
              <i>{{ i < step ? doneSummary(i) : s.s }}</i>
            </span>
          </li>
        </ol>
        <div class="rail-foot">
          <p>全部可跳过</p>
          <p>设置 → 通用 可重跑</p>
          <p>数据只存本机</p>
        </div>
      </aside>

      <section class="main">
        <header class="top">
          <div>
            <b>{{ STEPS[step].t }}</b>
            <span class="sn">第 {{ step + 1 }} / 4 步</span>
          </div>
          <button class="skip" @click="skip">跳过，先用空白</button>
        </header>

        <div class="body">
          <!-- ① 接上模型 -->
          <div v-if="step === 0" class="pane">
            <p class="say">
              Helm 不自带模型，用 OpenAI 兼容协议。Key 存系统凭据管理器，不写进配置文件——
              整个数据目录拷给别人也不泄露。
            </p>
            <div class="provrow">
              <button
                v-for="p in PROVIDERS"
                :key="p.key"
                :class="{ on: provider === p.key }"
                @click="pickProvider(p)"
              >
                <b>{{ p.name }}</b>
                <i>{{ p.note }}</i>
              </button>
            </div>
            <div class="two">
              <label>
                <span>Base URL</span>
                <input v-model="baseUrl" @input="result = null" spellcheck="false" placeholder="https://api.deepseek.com" />
              </label>
              <label>
                <span>模型<em>必填</em></span>
                <input v-model="modelName" @input="result = null" spellcheck="false" placeholder="deepseek-chat" />
              </label>
            </div>
            <label class="keyrow">
              <span>API Key<em>仅存本机</em></span>
              <div class="kf">
                <input
                  v-model="apiKey"
                  @input="result = null"
                  :type="showKey ? 'text' : 'password'"
                  spellcheck="false"
                  placeholder="sk-…"
                />
                <button @click="showKey = !showKey">{{ showKey ? "隐藏" : "显示" }}</button>
              </div>
              <i v-if="cfg?.has_key && !apiKey" class="has">已保存 · 留空则不动它</i>
            </label>

            <div class="testbox" :class="{ ok: result?.ok, bad: result && !result.ok }">
              <div class="tb">
                <b v-if="!result">还没测过。</b>
                <b v-else-if="result.ok">连通 · {{ result.latency_ms }} ms · 支持工具调用</b>
                <b v-else>{{ failTitle(result.error_kind) }}</b>
                <p v-if="!result">先测一下，别等进了首屏才发现。用一条最小请求验证：能不能连、延迟多少、支不支持 function calling。</p>
                <p v-else-if="result.ok">这条 Key 可以用，长上下文也没问题。</p>
                <p v-else>{{ result.message }}</p>
              </div>
              <button class="btn ghost" :disabled="testing" @click="testModel">
                {{ testing ? "测试中…" : "测试连接" }}
              </button>
            </div>
          </div>

          <!-- ② 选择要开的模块 -->
          <div v-else-if="step === 1" class="pane">
            <p class="say">
              首屏只放你真会看的东西。现在不勾的不会消失——它们进「卡片库」，之后随时能加回来。
            </p>
            <div class="mods">
              <button
                v-for="m in MODS"
                :key="m.id"
                class="mod"
                :class="{ on: isOn(m.id) }"
                @click="toggleMod(m.id)"
              >
                <span class="box">{{ isOn(m.id) ? "✓" : "" }}</span>
                <span class="mt"><b>{{ m.name }}</b><i>{{ m.desc }}</i></span>
                <span class="sp">{{ m.span }}</span>
              </button>
            </div>
            <div class="prev">
              当前组合 {{ onCount }} 卡<span v-if="combo"> · 布局 {{ combo }}</span>
            </div>
            <p class="note">剩下的模块不会消失：它们进「卡片库」，之后随时能加回来。</p>
          </div>

          <!-- ③ 让它认识你 -->
          <div v-else-if="step === 2" class="pane">
            <p class="say">这三条会直接写进核心记忆，每轮都注入上下文。一句就够，不必写全。</p>
            <div class="q">
              <div class="ql"><b>什么时候适合让你做难的事？</b><i>影响它安排深度工作的时段</i></div>
              <div class="seg">
                <button v-for="o in HOUR_OPTS" :key="o" :class="{ on: hours === o }" @click="hours = o">{{ o }}</button>
              </div>
            </div>
            <div class="q">
              <div class="ql"><b>现在主要在做什么？</b><i>它会给任务与笔记打标签</i></div>
              <input v-model="project" class="wide" spellcheck="false" placeholder="比如：Helm 桌面端 v0.8" />
            </div>
            <div class="q">
              <div class="ql"><b>它多久可以主动找你一次？</b><i>之后在设置 · Agent 里能改</i></div>
              <div class="seg">
                <button v-for="o in PRO_OPTS" :key="o" :class="{ on: proactive === o }" @click="proactive = o">{{ o }}</button>
              </div>
            </div>
            <div class="mem">
              <div class="mh">将写入核心记忆</div>
              <p v-for="[k, v] in memPairs" :key="k"><span>{{ v }}</span><i>· 来源：首次引导</i></p>
            </div>
          </div>

          <!-- ④ 就绪 -->
          <div v-else class="pane">
            <div class="sum">
              <div><span>模型</span><b>{{ sumModel }}</b></div>
              <div><span>首屏</span><b>{{ sumModules }}</b></div>
              <div><span>记忆</span><b>{{ sumMemory }}</b></div>
              <div><span>权限</span><b>{{ sumPerm }}</b></div>
            </div>
            <div class="q">
              <div class="ql"><b>第一次打开，先让它做什么？</b><i>可以选「先自己看看」</i></div>
              <div class="act">
                <button :class="{ on: action === 'plan' }" @click="action = 'plan'">
                  <b>规划今天</b><i>把它知道的今天整理成三件事</i>
                </button>
                <button :class="{ on: action === 'clips' }" @click="action = 'clips'">
                  <b>整理剪贴板</b><i>把复制过的一堆东西归类</i>
                </button>
                <button :class="{ on: action === 'none' }" @click="action = 'none'">
                  <b>先自己看看</b><i>不起跑任务</i>
                </button>
              </div>
            </div>
            <div class="nexts">
              <div>
                <b>它会先做三件小事</b>
                <p>08:30 一条简报、10:15 会前准备、18:30 日终复盘；不想被它在设置里关掉。</p>
              </div>
              <div>
                <b>每个写操作都留 checkpoint</b>
                <p>改文件、归档剪贴板、删待办，都能在「变更」里回到前一步之前。</p>
              </div>
              <div>
                <b>不确定就问你</b>
                <p>当前「协助」档：读的自己做，写的先问你。</p>
              </div>
            </div>
            <p class="kt">按 Ctrl K 随时把它叫出来；Esc 从全屏回窗口。</p>
          </div>
        </div>

        <footer class="bot">
          <span class="hint">{{ err || hint }}</span>
          <div class="acts">
            <button class="btn ghost" :disabled="step === 0 || busy" @click="step -= 1">上一步</button>
            <button class="btn primary" :disabled="busy" @click="next">
              {{ step === 3 ? "进入 Helm" : busy ? "保存中…" : "下一步" }}
            </button>
          </div>
        </footer>
      </section>
    </div>
  </div>
</template>

<style scoped>
.scrim {
  position: fixed;
  inset: 0;
  z-index: 78;
  display: grid;
  place-items: center;
  background: var(--scrim);
  backdrop-filter: blur(5px);
  animation: fade 200ms ease;
}
@keyframes fade {
  from { opacity: 0; }
}
.win {
  position: relative;
  z-index: 79;
  width: 960px;
  max-width: calc(100vw - 80px);
  height: 556px;
  max-height: calc(100vh - 80px);
  display: grid;
  grid-template-columns: 218px minmax(0, 1fr);
  border-radius: 22px;
  border: 1px solid rgb(var(--tint-rgb) / 0.07);
  background: var(--surface);
  backdrop-filter: blur(24px);
  box-shadow: 0 40px 120px var(--shadow-float);
  overflow: hidden;
  animation: pop 240ms cubic-bezier(0.2, 0.9, 0.3, 1);
}
@keyframes pop {
  from { opacity: 0; transform: translateY(8px) scale(0.99); }
}

/* ── 左栏 ─────────────────────────────────────────── */
.rail {
  display: flex;
  flex-direction: column;
  padding: 22px 16px 16px;
  border-right: 1px solid var(--line);
  background: rgb(var(--tint-rgb) / 0.012);
}
.brand {
  display: flex;
  align-items: center;
  gap: 8px;
}
.logo {
  width: 31px;
  height: 31px;
  border-radius: 9px;
  display: grid;
  place-items: center;
  font-family: var(--display);
  font-size: 15px;
  color: var(--ink);
  background: var(--lime);
}
.bt {
  font-family: var(--display);
  font-size: 12px;
  letter-spacing: 0.2em;
}
.sub {
  margin: 8px 0 0 0;
  font-family: var(--mono);
  font-size: 7px;
  color: var(--faint);
  letter-spacing: 0.12em;
}
.steps {
  list-style: none;
  margin: 20px 0 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.steps li {
  display: flex;
  align-items: flex-start;
  gap: 9px;
  padding: 8px 9px;
  border: 1px solid transparent;
  border-radius: 10px;
}
.steps li.cur {
  border-color: rgb(var(--lime-rgb) / 0.32);
  background: rgb(var(--lime-rgb) / 0.055);
}
.no {
  flex: none;
  width: 17px;
  height: 17px;
  border-radius: 5px;
  display: grid;
  place-items: center;
  font-family: var(--mono);
  font-size: 8px;
  color: var(--faint);
  border: 1px solid var(--line-2);
}
.steps li.cur .no {
  color: var(--ink);
  background: var(--lime);
  border-color: var(--accent-line);
}
.steps li.done .no {
  color: var(--accent-fg);
  border-color: rgb(var(--lime-rgb) / 0.3);
}
.tx {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}
.tx b {
  font-size: 11px;
  font-weight: 500;
  color: var(--muted);
}
.steps li.cur .tx b {
  color: var(--text);
}
.steps li.done .tx b {
  color: var(--faint);
}
.tx i {
  font-style: normal;
  font-size: 8px;
  color: var(--faint);
  line-height: 1.5;
}
.rail-foot {
  margin-top: auto;
  display: flex;
  flex-direction: column;
  gap: 3px;
}
.rail-foot p {
  margin: 0;
  font-family: var(--mono);
  font-size: 7px;
  color: var(--faint);
  letter-spacing: 0.06em;
}

/* ── 主区 ─────────────────────────────────────────── */
.main {
  display: flex;
  flex-direction: column;
  min-width: 0;
}
.top {
  flex: none;
  display: flex;
  align-items: center;
  padding: 18px 22px 12px;
}
.top b {
  font-size: 15px;
  font-weight: 500;
}
.sn {
  margin-left: 10px;
  font-family: var(--mono);
  font-size: 8px;
  color: var(--faint);
}
.skip {
  margin-left: auto;
  font-size: 9.5px;
  color: var(--faint);
}
.skip:hover {
  color: var(--amber-fg);
}
.body {
  flex: 1;
  min-height: 0;
  overflow: auto;
  padding: 2px 22px 8px;
}
.pane {
  display: flex;
  flex-direction: column;
  gap: 13px;
}
.say {
  margin: 0;
  font-size: 10px;
  line-height: 1.8;
  color: var(--muted);
  max-width: 620px;
}

/* ① 模型 */
.provrow {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 10px;
}
.provrow button {
  display: flex;
  flex-direction: column;
  gap: 3px;
  padding: 9px 10px;
  border: 1px solid var(--line);
  border-radius: 11px;
  text-align: left;
}
.provrow button b {
  font-size: 11px;
  font-weight: 500;
  color: var(--muted);
}
.provrow button i {
  font-style: normal;
  font-size: 8px;
  color: var(--faint);
}
.provrow button.on {
  border-color: rgb(var(--lime-rgb) / 0.4);
  background: rgb(var(--lime-rgb) / 0.05);
}
.provrow button.on b {
  color: var(--accent-fg);
}
.two {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 220px;
  gap: 10px;
}
label {
  display: flex;
  flex-direction: column;
  gap: 5px;
}
label > span {
  display: flex;
  align-items: center;
  gap: 6px;
  font-family: var(--mono);
  font-size: 7.5px;
  color: var(--faint);
  letter-spacing: 0.08em;
  text-transform: uppercase;
}
label em {
  font-style: normal;
  font-size: 7px;
  color: var(--cyan-fg);
  letter-spacing: 0;
  text-transform: none;
}
label .kf {
  display: flex;
  gap: 6px;
}
input {
  height: 31px;
  padding: 0 10px;
  border: 1px solid var(--line);
  border-radius: 9px;
  background: var(--well);
  font-size: 11px;
  min-width: 0;
}
input:focus {
  border-color: rgb(var(--lime-rgb) / 0.3);
}
.kf input {
  flex: 1;
  min-width: 0;
}
.kf button {
  flex: none;
  height: 31px;
  padding: 0 11px;
  border: 1px solid var(--line);
  border-radius: 9px;
  font-size: 9.5px;
  color: var(--muted);
}
.has {
  font-style: normal;
  font-size: 8px;
  color: var(--accent-fg);
  opacity: 0.8;
}
.testbox {
  display: flex;
  align-items: center;
  gap: 14px;
  padding: 12px 14px;
  border: 1px dashed var(--line-2);
  border-radius: 12px;
}
.testbox.ok {
  border-style: solid;
  border-color: rgb(var(--lime-rgb) / 0.45);
  background: rgb(var(--lime-rgb) / 0.04);
}
.testbox.bad {
  border-style: solid;
  border-color: rgb(var(--red-rgb) / 0.45);
  background: rgb(var(--red-rgb) / 0.04);
}
.tb {
  flex: 1;
  min-width: 0;
}
.tb b {
  font-size: 10.5px;
  font-weight: 500;
  color: var(--text);
}
.testbox.ok .tb b {
  color: var(--accent-fg);
}
.testbox.bad .tb b {
  color: var(--red-fg);
}
.tb p {
  margin: 4px 0 0;
  font-size: 9px;
  line-height: 1.7;
  color: var(--faint);
}

/* ② 模块 */
.mods {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 8px;
}
.mod {
  display: flex;
  align-items: center;
  gap: 9px;
  padding: 8px 10px;
  border: 1px solid var(--line);
  border-radius: 10px;
  text-align: left;
  opacity: 0.7;
}
.mod.on {
  opacity: 1;
  border-color: rgb(var(--lime-rgb) / 0.34);
  background: rgb(var(--lime-rgb) / 0.04);
}
.box {
  flex: none;
  width: 15px;
  height: 15px;
  border-radius: 4px;
  display: grid;
  place-items: center;
  border: 1px solid var(--line-2);
  font-size: 9px;
  color: var(--ink);
}
.mod.on .box {
  background: var(--lime);
  border-color: var(--accent-line);
}
.mt {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
  flex: 1;
}
.mt b {
  font-size: 11px;
  font-weight: 500;
  color: var(--muted);
}
.mod.on .mt b {
  color: var(--text);
}
.mt i {
  font-style: normal;
  font-size: 8px;
  color: var(--faint);
}
.sp {
  flex: none;
  font-family: var(--mono);
  font-size: 7px;
  color: var(--faint);
}
.prev {
  padding: 8px 11px;
  border-radius: 9px;
  background: rgb(var(--cyan-rgb) / 0.055);
  border: 1px solid rgb(var(--cyan-rgb) / 0.16);
  font-family: var(--mono);
  font-size: 8.5px;
  color: var(--cyan-fg);
}
.note {
  margin: 0;
  font-size: 9px;
  color: var(--faint);
}

/* ③ 记忆 */
.q {
  display: flex;
  flex-direction: column;
  gap: 7px;
}
.ql {
  display: flex;
  align-items: baseline;
  gap: 8px;
}
.ql b {
  font-size: 10.5px;
  font-weight: 500;
  color: var(--text);
}
.ql i {
  font-style: normal;
  font-size: 8px;
  color: var(--faint);
}
.seg {
  display: flex;
  gap: 6px;
}
.seg button {
  height: 27px;
  padding: 0 11px;
  border: 1px solid var(--line);
  border-radius: 8px;
  font-size: 10px;
  color: var(--muted);
}
.seg button.on {
  border-color: rgb(var(--lime-rgb) / 0.45);
  color: var(--accent-fg);
  background: rgb(var(--lime-rgb) / 0.06);
}
.wide {
  width: 100%;
}
.mem {
  padding: 10px 12px;
  border-radius: 10px;
  background: rgb(var(--cyan-rgb) / 0.045);
  border: 1px solid rgb(var(--cyan-rgb) / 0.14);
}
.mh {
  font-family: var(--mono);
  font-size: 7.5px;
  color: var(--cyan-fg);
  letter-spacing: 0.1em;
  margin-bottom: 6px;
}
.mem p {
  margin: 0 0 3px;
  font-size: 9.5px;
  color: var(--muted);
  display: flex;
  gap: 8px;
}
.mem p i {
  font-style: normal;
  font-family: var(--mono);
  font-size: 7.5px;
  color: var(--faint);
}

/* ④ 就绪 */
.sum {
  display: flex;
  flex-direction: column;
  gap: 6px;
  padding: 11px 13px;
  border-radius: 11px;
  border: 1px solid var(--line);
  background: rgb(var(--tint-rgb) / 0.018);
}
.sum div {
  display: grid;
  grid-template-columns: 64px minmax(0, 1fr);
  gap: 10px;
  align-items: baseline;
}
.sum span {
  font-family: var(--mono);
  font-size: 8px;
  color: var(--faint);
  letter-spacing: 0.06em;
}
.sum b {
  font-size: 10.5px;
  font-weight: 400;
  color: var(--muted);
}
.act {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 8px;
}
.act button {
  display: flex;
  flex-direction: column;
  gap: 3px;
  padding: 9px 10px;
  border: 1px solid var(--line);
  border-radius: 10px;
  text-align: left;
}
.act button b {
  font-size: 10.5px;
  font-weight: 500;
  color: var(--muted);
}
.act button i {
  font-style: normal;
  font-size: 8px;
  color: var(--faint);
}
.act button.on {
  border-color: rgb(var(--lime-rgb) / 0.42);
  background: rgb(var(--lime-rgb) / 0.05);
}
.act button.on b {
  color: var(--accent-fg);
}
.nexts {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 10px;
}
.nexts div {
  padding: 10px 11px;
  border: 1px solid var(--line);
  border-radius: 10px;
  background: rgb(var(--tint-rgb) / 0.014);
}
.nexts b {
  font-size: 9.5px;
  font-weight: 500;
  color: var(--muted);
}
.nexts p {
  margin: 5px 0 0;
  font-size: 8.5px;
  line-height: 1.65;
  color: var(--faint);
}
.kt {
  margin: 0;
  font-family: var(--mono);
  font-size: 8px;
  color: var(--faint);
}

/* 底栏 */
.bot {
  flex: none;
  display: flex;
  align-items: center;
  gap: 14px;
  padding: 12px 22px 16px;
  border-top: 1px solid var(--line);
}
.hint {
  font-family: var(--mono);
  font-size: 7.5px;
  color: var(--faint);
  letter-spacing: 0.04em;
  flex: 1;
  min-width: 0;
}
.acts {
  display: flex;
  gap: 8px;
}
.btn {
  height: 30px;
  padding: 0 15px;
  border-radius: 8px;
  font-size: 11px;
  font-weight: 500;
}
.btn.ghost {
  border: 1px solid var(--line);
  color: var(--muted);
}
.btn.ghost:disabled {
  opacity: 0.4;
}
.btn.primary {
  color: var(--ink);
  background: var(--lime);
}
.btn.primary:disabled {
  opacity: 0.55;
}
</style>
