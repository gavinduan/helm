<script setup lang="ts">
// 系统与天气。
// CPU / 内存走 sysinfo 真读数（Rust 侧 sys.rs）；天气走 open-meteo：
// 先读缓存立刻画出来，再在后台换新——首屏不该为了一个温度等网络，
// 断网时也照旧显示上次的值（标注几小时前），只是不假装它是最新的。
// 日出日落是本地天文近似，不联网。
import { computed, onMounted, onUnmounted, ref } from "vue";
import { invoke } from "../lib/ipc";
import { ago, cached, fetchWeather, label, samePlace, sky, stale, type Weather } from "../lib/weather";
import { FALLBACK, current as whereAmI, detect, setManual, type Place } from "../lib/place";

const now = ref(new Date());
let t = 0;
onMounted(() => (t = window.setInterval(() => (now.value = new Date()), 30000)));
onUnmounted(() => clearInterval(t));

interface Usage {
  cpu: number;
  mem_used: number;
  mem_total: number;
  mem_pct: number;
  uptime: number;
}

const usage = ref<Usage | null>(null);
const usageErr = ref("");
let poll = 0;

async function readUsage() {
  try {
    usage.value = await invoke<Usage>("sys_usage");
    usageErr.value = "";
  } catch (e) {
    usageErr.value = String(e);
  }
}
onMounted(() => {
  readUsage();
  // 3 秒一次：足够看出波动，又不会为了一个数字把主线程叫醒太勤。
  poll = window.setInterval(readUsage, 3000);
});
onUnmounted(() => clearInterval(poll));

const cpu = computed(() => (usage.value ? Math.round(usage.value.cpu) : null));
const memPct = computed(() => (usage.value ? Math.round(usage.value.mem_pct) : null));
const memLabel = computed(() => {
  if (!usage.value) return "";
  const g = (n: number) => (n / 1024 ** 3).toFixed(1);
  return `${g(usage.value.mem_used)} / ${g(usage.value.mem_total)} GB`;
});
const uptime = computed(() => {
  if (!usage.value) return "";
  const d = Math.floor(usage.value.uptime / 86400);
  const h = Math.floor((usage.value.uptime % 86400) / 3600);
  return d > 0 ? `${d} 天 ${h} 小时` : `${h} 小时`;
});

// ---- 天气 ----
// 地点是「三级降级」来的（lib/place.ts）：手动 > 系统定位 > IP。
// src='default' 表示没定到、用的是兜底值——这时候地名后面不加「定位」两个字，
// 因为那是猜的，说成定位过的就是骗人。
const place = ref<Place>(FALLBACK);
const wx = ref<Weather | null>(null);
const wxErr = ref("");
const wxBusy = ref(false);
const WX_EVERY = 30 * 60 * 1000;

async function refreshWeather(force = false) {
  if (!force && wx.value && !stale(wx.value) && samePlace(wx.value, place.value.lat, place.value.lon)) return;
  wxBusy.value = true;
  try {
    wx.value = await fetchWeather(place.value);
    wxErr.value = "";
  } catch (e) {
    // 有旧值就不报错：过期数据加「N 小时前」比「取不到」有用。
    if (!wx.value) wxErr.value = "天气取不到";
  } finally {
    wxBusy.value = false;
  }
}

let wxTimer = 0;
onMounted(async () => {
  // 先画缓存（哪怕它是别的城市的，下面会立刻校正），再定地点、再取天气。
  // 顺序很重要：等定位就该先有内容在屏幕上，而不是一片空白。
  wx.value = await cached();
  place.value = await whereAmI();
  if (wx.value && !samePlace(wx.value, place.value.lat, place.value.lon)) {
    // 地点变了，旧温度是别人的：清掉再取，免得停留在一个错城市上。
    wx.value = null;
  }
  void refreshWeather();
  wxTimer = window.setInterval(() => void refreshWeather(), WX_EVERY);
});
onUnmounted(() => clearInterval(wxTimer));

/** 手动换个地方：先按名字查坐标（open-meteo geocoding，免 key，中文可用），
 *  查到就记住；查不到就如实说，不硬套一个相近的。 */
const cityDraft = ref("");
const cityBusy = ref(false);
const cityOpen = ref(false);
const cityErr = ref("");
async function pickCity() {
  const q = cityDraft.value.trim();
  if (!q) return;
  cityBusy.value = true;
  cityErr.value = "";
  try {
    const u = "https://geocoding-api.open-meteo.com/v1/search?count=1&language=zh&format=json&name=" + encodeURIComponent(q);
    const res = await fetch(u, { cache: "no-store" });
    const j: any = await res.json();
    const hit = j?.results?.[0];
    if (!hit) {
      cityErr.value = "没找到「" + q + "」，换个写法试试";
      return;
    }
    place.value = await setManual(hit.name, hit.latitude, hit.longitude, hit.timezone || "auto");
    cityOpen.value = false;
    cityDraft.value = "";
    wx.value = null;
    await refreshWeather(true);
  } catch (e) {
    cityErr.value = "查不到这个地名：" + String(e);
  } finally {
    cityBusy.value = false;
  }
}

/** 重新自动定位一次（换了网络、搬了家）。手动设过的不动——那是人明确说的。 */
async function reDetect() {
  cityBusy.value = true;
  cityErr.value = "";
  try {
    place.value = await detect();
    wx.value = null;
    await refreshWeather(true);
  } catch {
    cityErr.value = "定不到位置 · 用回上次的";
  } finally {
    cityBusy.value = false;
  }
}

const wxLabel = computed(() => (wx.value ? label(wx.value.code) : ""));
const wxIcon = computed(() => (wx.value ? sky(wx.value.code) : "cloud"));
const wxAge = computed(() => (wx.value ? ago(wx.value.at) : ""));
const wxOld = computed(() => (wx.value ? stale(wx.value) : false));
/** 地名的后缀：只有真定过才标「定位」；兜底值的「上海」就是一个猜测，不标。 */
const placeTag = computed(() => {
  if (place.value.src === "manual") return "";
  if (place.value.src === "gps") return " · 定位";
  if (place.value.src === "ip") return " · 按网络";
  return "";
});
// 未来 12 小时的温度曲线。宽度映射到 viewBox 0..120，高度分 24 档——
// 有个形状就够了，读数在上面已经有数字，这条线只负责「后面会冷还是会暖」。
const curve = computed(() => {
  const w = wx.value;
  if (!w || w.hours.length < 6) return null;
  const h0 = new Date().getHours();
  const seq: number[] = [];
  for (let i = 0; i < 12; i++) {
    const v = w.hours[(h0 + i) % 24];
    if (typeof v === "number") seq.push(v);
  }
  if (seq.length < 6) return null;
  const lo = Math.min(...seq);
  const hi = Math.max(...seq);
  // 温差小于 3° 时别把 1° 的起伏拉满整张图：那样看起来像要变天，其实没有。
  const span = Math.max(3, hi - lo);
  const pts = seq.map((v, i) => {
    const x = (i / (seq.length - 1)) * 120;
    const y = 26 - ((v - lo) / span) * 20;
    return x.toFixed(1) + "," + y.toFixed(1);
  });
  return { pts: pts.join(" "), lo, hi, next: seq[seq.length - 1] };
});
// NOAA 简化算法，坐标来自 place，误差约 1 分钟，够用。
// TZ 用天气数据里的真实偏移（秒 → 小时）：机器在 A 地、看 B 地天气时，
// 用本机时区算出来的日出会是 B 地那个时区的钟点，差好几个小时。

function tzHours(): number {
  const off = wx.value?.tz_offset ?? -now.value.getTimezoneOffset() * 60;
  return off / 3600;
}

function sunTime(isRise: boolean): string {
  const d = now.value;
  const dayOfYear = Math.floor((Date.UTC(d.getFullYear(), d.getMonth(), d.getDate()) - Date.UTC(d.getFullYear(), 0, 0)) / 86400000);
  const g = ((2 * Math.PI) / 365) * (dayOfYear - 1);
  const eq = 229.18 * (0.000075 + 0.001868 * Math.cos(g) - 0.032077 * Math.sin(g) - 0.014615 * Math.cos(2 * g) - 0.040849 * Math.sin(2 * g));
  const decl = 0.006918 - 0.399912 * Math.cos(g) + 0.070257 * Math.sin(g) - 0.006758 * Math.cos(2 * g) + 0.000907 * Math.sin(2 * g);
  const latR = (place.value.lat * Math.PI) / 180;
  const cosH = Math.cos((90.833 * Math.PI) / 180) / (Math.cos(latR) * Math.cos(decl)) - Math.tan(latR) * Math.tan(decl);
  if (cosH < -1 || cosH > 1) return "--:--";
  const ha = (Math.acos(cosH) * 180) / Math.PI;
  const noon = 720 - 4 * place.value.lon - eq + tzHours() * 60;
  const minutes = isRise ? noon - 4 * ha : noon + 4 * ha;
  const h = Math.floor(minutes / 60) % 24;
  const m = Math.round(minutes % 60);
  return `${String(h).padStart(2, "0")}:${String(m).padStart(2, "0")}`;
}

const rise = computed(() => sunTime(true));
const set = computed(() => sunTime(false));
const dayLen = computed(() => {
  const [rh, rm] = rise.value.split(":").map(Number);
  const [sh, sm] = set.value.split(":").map(Number);
  if (Number.isNaN(rh) || Number.isNaN(sh)) return "";
  const mins = sh * 60 + sm - (rh * 60 + rm);
  return `${Math.floor(mins / 60)} 小时 ${mins % 60} 分`;
});
</script><template>
  <article class="card">
    <header>
      <h3>系统</h3>
      <span class="st">正常</span>
    </header>
    <div class="metric">
      <div class="row">
        <span>CPU</span>
        <b :class="{ todo: cpu === null }">{{ cpu === null ? "—" : cpu + "%" }}</b>
      </div>
      <div class="bar"><i :style="{ width: (cpu ?? 0) + '%' }" /></div>
    </div>
    <div class="metric">
      <div class="row">
        <span>内存</span>
        <b :class="{ todo: memPct === null }">{{ memPct === null ? "—" : memPct + "%" }}</b>
      </div>
      <div class="bar cyan"><i :style="{ width: (memPct ?? 0) + '%' }" /></div>
    </div>
    <p class="note">{{ usageErr ? usageErr : memLabel + " · 已开机 " + uptime }}</p>

    <div class="sep" />

    <!-- 天气：一个数字 + 一句话。要更细的去点它，卡片上不堆指标。 -->
    <header class="wxh">
      <h3>天气</h3>
      <button
        class="city"
        :class="{ old: wxOld }"
        :title="'点一下换个地方' + (wx ? ' · 更新于 ' + wxAge : '')"
        @click="cityOpen = !cityOpen"
      >
        {{ place.name }}<em>{{ placeTag }}</em><span v-if="wx && wxOld"> · {{ wxAge }}</span>
      </button>
    </header>

    <!-- 换地方：先按名字查（准），查不到再自动定（省事）。两个都放这儿，
         因为「我在哪儿」是这三天里唯一会变的东西，不该藏进设置页。 -->
    <div v-if="cityOpen" class="pick">
      <div class="pk-row">
        <input
          v-model="cityDraft"
          class="pk-in"
          placeholder="城市名，比如 杭州"
          spellcheck="false"
          @keydown.enter="pickCity"
        />
        <button class="pk-go" :disabled="cityBusy || !cityDraft.trim()" @click="pickCity">用这个</button>
      </div>
      <div class="pk-foot">
        <button class="pk-auto" :disabled="cityBusy" @click="reDetect">
          {{ cityBusy ? "定位中…" : "自动定位" }}
        </button>
        <span v-if="cityErr" class="pk-err">{{ cityErr }}</span>
        <span v-else-if="place.src === 'default'" class="pk-err">现在用的是兜底地点</span>
      </div>
    </div>
    <div v-if="wx" class="wx">
      <div class="ico" :class="wxIcon">
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round">
          <template v-if="wxIcon === 'sun'">
            <circle cx="12" cy="12" r="4.2" />
            <path d="M12 2.6v2.2M12 19.2v2.2M2.6 12h2.2M19.2 12h2.2M5.4 5.4l1.6 1.6M17 17l1.6 1.6M18.6 5.4L17 7M7 17l-1.6 1.6" />
          </template>
          <template v-else-if="wxIcon === 'partly'">
            <circle cx="9" cy="9" r="3.1" />
            <path d="M9 3.4v1.6M14.6 9h1.6M12.4 5.6l1.1 1.1" />
            <path d="M7.5 18.5h8.2a3.1 3.1 0 0 0 .3-6.2 4.2 4.2 0 0 0-8-1.2 3.3 3.3 0 0 0-.5 6.5z" />
          </template>
          <template v-else-if="wxIcon === 'cloud' || wxIcon === 'fog'">
            <path d="M7 17.5h9.4a3.2 3.2 0 0 0 .3-6.4 4.4 4.4 0 0 0-8.4-1.3A3.4 3.4 0 0 0 7 17.5z" />
            <template v-if="wxIcon === 'fog'"><path d="M5 20.4h11M7.5 22.6h8" opacity=".55" /></template>
          </template>
          <template v-else-if="wxIcon === 'drizzle' || wxIcon === 'rain'">
            <path d="M7 14.6h9.4a3.2 3.2 0 0 0 .3-6.4 4.4 4.4 0 0 0-8.4-1.3A3.4 3.4 0 0 0 7 14.6z" />
            <path d="M8.6 17.4l-.9 2.4M12.2 17.4l-.9 2.4M15.8 17.4l-.9 2.4" :opacity="wxIcon === 'drizzle' ? .5 : .9" />
          </template>
          <template v-else-if="wxIcon === 'snow'">
            <path d="M7 14h9.4a3.2 3.2 0 0 0 .3-6.4 4.4 4.4 0 0 0-8.4-1.3A3.4 3.4 0 0 0 7 14z" />
            <path d="M9 17.6h.01M12 19.8h.01M15 17.6h.01M10.5 21.4h.01M13.5 21.4h.01" stroke-width="2" />
          </template>
          <template v-else>
            <path d="M7 13.6h9.4a3.2 3.2 0 0 0 .3-6.4 4.4 4.4 0 0 0-8.4-1.3A3.4 3.4 0 0 0 7 13.6z" />
            <path d="M12.6 16l-2.2 3.4h2.6L12 22.8" />
          </template>
        </svg>
      </div>
      <div class="wt">
        <div class="temp">{{ wx.temp }}<span>°</span></div>
        <div class="desc">{{ wxLabel }}<em>体感 {{ wx.feels }}°</em></div>
      </div>
    </div>
    <div v-else class="wx none">
      <p>{{ wxErr || "取天气中…" }}</p>
      <button v-if="wxErr" class="retry" :disabled="wxBusy" @click="refreshWeather(true)">重试</button>
    </div>
    <div v-if="wx" class="wmeta">
      <span>最高 {{ wx.hi }}°</span>
      <span>最低 {{ wx.lo }}°</span>
      <span>湿度 {{ wx.hum }}%</span>
    </div>

    <div v-if="curve" class="curve">
      <svg viewBox="0 0 120 30" preserveAspectRatio="none">
        <polyline :points="curve.pts" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round" stroke-linecap="round" />
      </svg>
      <div class="clab"><span>现在 {{ wx?.temp }}°</span><span>12 小时后 {{ curve.next }}°</span></div>
    </div>

    <div class="sep" />

    <header class="wxh">
      <h3>日照</h3>
      <span class="st">{{ place.name }}</span>
    </header>
    <div class="sun">
      <div><b>{{ rise }}</b><span>日出</span></div>
      <div><b>{{ set }}</b><span>日落</span></div>
      <div class="len"><b>{{ dayLen }}</b><span>白昼</span></div>
    </div>
  </article>
</template>
<style scoped>
.card {
  height: 100%;
  display: flex;
  flex-direction: column;
  padding: 14px 16px 13px;
  border: 1px solid var(--line);
  border-radius: 18px;
  background: var(--panel);
  overflow: hidden;
}
header {
  display: flex;
  align-items: baseline;
  gap: 8px;
  padding-bottom: 7px;
}
h3 {
  margin: 0;
  font-size: 11.5px;
  font-weight: 500;
  color: var(--muted);
}
.st {
  margin-left: auto;
  font-family: var(--mono);
  font-size: 8.5px;
  color: var(--accent-fg);
  opacity: 0.75;
}
.city {
  margin-left: auto;
  font-family: var(--mono);
  font-size: 8.5px;
  color: var(--faint);
  transition: color 130ms;
}
.city:hover {
  color: var(--cyan-fg);
}
.city.old {
  color: var(--amber-fg);
  opacity: 0.62;
}
.metric {
  margin-bottom: 6px;
}
.row {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  font-size: 10.5px;
  color: var(--faint);
  margin-bottom: 4px;
}
.row b {
  font-family: var(--mono);
  font-size: 9px;
  font-weight: 400;
}
.todo {
  color: var(--faint);
  opacity: 0.7;
}
.bar {
  height: 3px;
  border-radius: 2px;
  background: rgb(var(--tint-rgb) / 0.05);
  overflow: hidden;
}
.bar i {
  display: block;
  height: 100%;
  background: var(--lime);
  border-radius: 2px;
}
.bar.cyan i {
  background: var(--cyan);
}
.note {
  margin: 2px 0 0;
  font-family: var(--mono);
  font-size: 8.5px;
  color: var(--faint);
  opacity: 0.6;
}
/* 分段之间用一条线隔开（DESIGN §6：侧栏允许 system/weather 分段）。 */
.sep {
  height: 1px;
  background: var(--line);
  margin: auto 0 9px;
}
/* ---- 天气 ---- */
.wx {
  display: flex;
  align-items: center;
  gap: 10px;
}
.ico {
  flex: none;
  width: 34px;
  height: 34px;
  display: grid;
  place-items: center;
  border-radius: 50%;
  color: var(--amber-fg);
  background: radial-gradient(circle at 35% 30%, rgb(var(--amber-rgb) / 0.2), rgb(var(--amber-rgb) / 0.03));
  border: 1px solid rgb(var(--amber-rgb) / 0.16);
}
.ico svg {
  width: 18px;
  height: 18px;
}
.ico.rain,
.ico.drizzle,
.ico.snow,
.ico.storm {
  color: var(--cyan-fg);
  background: radial-gradient(circle at 35% 30%, rgb(var(--cyan-rgb) / 0.18), rgb(var(--cyan-rgb) / 0.03));
  border-color: rgb(var(--cyan-rgb) / 0.16);
}
.wt {
  min-width: 0;
}
.temp {
  font-family: var(--display);
  font-size: 27px;
  font-weight: 300;
  line-height: 1;
  letter-spacing: -1px;
}
.temp span {
  font-size: 15px;
  vertical-align: top;
  margin-left: 1px;
}
.desc {
  margin-top: 3px;
  font-size: 9.5px;
  color: var(--muted);
}
.desc em {
  font-style: normal;
  margin-left: 5px;
  color: var(--faint);
}
.wx.none {
  justify-content: space-between;
  min-height: 34px;
}
.wx.none p {
  margin: 0;
  font-size: 10px;
  color: var(--faint);
}
.retry {
  font-size: 9.5px;
  padding: 2px 7px;
  border-radius: 5px;
  border: 1px solid var(--line);
  color: var(--faint);
}
.retry:hover {
  color: var(--text);
}
.wmeta {
  display: flex;
  gap: 12px;
  margin-top: 6px;
  font-family: var(--mono);
  font-size: 8px;
  color: var(--faint);
  opacity: 0.75;
}
.curve {
  margin-top: 8px;
  color: rgb(var(--cyan-rgb) / 0.5);
}
.curve svg {
  display: block;
  width: 100%;
  height: 26px;
  overflow: visible;
}
.clab {
  display: flex;
  justify-content: space-between;
  margin-top: 3px;
  font-family: var(--mono);
  font-size: 7.5px;
  color: var(--faint);
  opacity: 0.7;
}
.sun {
  display: flex;
  align-items: baseline;
  gap: 14px;
}
.sun div {
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.sun b {
  font-family: var(--mono);
  font-size: 13px;
  font-weight: 400;
  color: var(--text);
  letter-spacing: 0.5px;
}
.sun span {
  font-size: 9px;
  color: var(--faint);
}
.len {
  margin-left: auto;
  text-align: right;
  flex: none;
}
.len b {
  font-size: 10px;
  color: var(--muted);
}
/* ---- 换地方 ---- */
.city em {
  font-style: normal;
  color: var(--faint);
  font-size: 8px;
  margin-left: 1px;
}
.pick {
  flex: none;
  margin: 0 0 8px;
  padding: 7px 8px;
  border: 1px dashed rgb(var(--tint-rgb) / 0.16);
  border-radius: 8px;
  background: rgb(var(--tint-rgb) / 0.014);
  animation: fade 160ms ease;
}
.pk-row {
  display: flex;
  gap: 5px;
}
.pk-in {
  flex: 1;
  min-width: 0;
  height: 22px;
  padding: 0 7px;
  border: 1px solid var(--line);
  border-radius: 5px;
  background: var(--well);
  color: var(--fg);
  font-size: 9.5px;
}
.pk-in:focus {
  outline: none;
  border-color: rgb(var(--lime-rgb) / 0.35);
}
.pk-go {
  flex: none;
  height: 22px;
  padding: 0 9px;
  border-radius: 5px;
  background: rgb(var(--lime-rgb) / 0.1);
  border: 1px solid rgb(var(--lime-rgb) / 0.28);
  color: var(--accent-fg);
  font-size: 9px;
}
.pk-go:disabled, .pk-auto:disabled {
  opacity: 0.45;
}
.pk-foot {
  display: flex;
  align-items: center;
  gap: 7px;
  margin-top: 5px;
}
.pk-auto {
  flex: none;
  font-size: 8px;
  color: var(--muted);
  border-bottom: 1px dashed rgb(var(--tint-rgb) / 0.16);
  padding: 0 0 1px;
}
.pk-auto:hover {
  color: var(--cyan-fg);
}
.pk-err {
  font-size: 8px;
  color: var(--amber-fg);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
@keyframes fade {
  from { opacity: 0; transform: translateY(-2px); }
  to { opacity: 1; transform: none; }
}
</style>