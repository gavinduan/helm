<script setup lang="ts">
// 速达完整视图：搜索 → 分类 → 一键启动。
//
// v0.59：扫描覆盖开始菜单能扫到的一切；扫不到的绿色软件由「添加应用」或把文件拖到
// 这页里来登记（只记路径，不复制文件，不写开始菜单）。手动条目可以移除。
// v0.62：手动条目还可以就地改名 / 换路径（只改登记；扫描出来的条目不动）。
// v0.97：速达支持自定义——任何条目都能改显示名（别名，原名与次数保留）、置顶、隐藏；
// 隐藏的收进「已隐藏 N」，随时恢复。手动条目仍可改路径 / 移除。
// v0.100：绿色软件手动添加增强——可选填「启动参数」与「工作目录」（任意条目在自定义面板里也能加/清），
// 面板占位与提示按平台给（app_info.os，Windows / macOS / Linux 各自口径），拖拽导入仍按平台校验。
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { ensureIcons, iconOf, iconVersion, refreshIcons } from "../lib/appIcons";
import { appOrder, cleanAlias, displayName, hasAlias } from "../lib/appDisplay";
import { hasLaunchText, launchBadge, launchNote, manualOs, manualTip, type ManualOs } from "../lib/appManual";
import { ago, inTauri, invoke, type AppAddSkip, type AppImportOutcome, type AppItem, type AppLaunch } from "../lib/ipc";
import { bumpApps } from "../lib/bus";

const all = ref<AppItem[]>([]);
/** v0.97：被隐藏的条目（不在 all 里），单独取回来给「已隐藏」区。 */
const hiddenApps = ref<AppItem[]>([]);
const showHidden = ref(false);
const query = ref("");
const cat = ref<string>("__all__");
const busy = ref(false);
const loading = ref(true);
const scanning = ref(false);
const flash = ref("");
const searchBox = ref<HTMLInputElement | null>(null);
let flashTimer = 0;

// v0.59：手动添加 / 移除 / 拖拽导入。
const adding = ref(false);
const addName = ref("");
const addTarget = ref("");
const addError = ref("");
const addBusy = ref(false);
const addNameEl = ref<HTMLInputElement | null>(null);
const addTargetEl = ref<HTMLInputElement | null>(null);
// v0.100：可选启动参数与工作目录（绿色软件常用：--portable、指定数据目录等）。
const addArgs = ref("");
const addDir = ref("");
const os = ref<ManualOs>("windows");
const tip = computed(() => manualTip(os.value));
const removeFor = ref<number | null>(null);
const removing = ref(false);
let removeTimer = 0;
const dragOver = ref(false);
/** 最近一次导入里没加上的（拖拽或手动添加都能记到这里）。 */
const skips = ref<AppAddSkip[]>([]);
let skipsTimer = 0;
const rootEl = ref<HTMLElement | null>(null);
let unDragDrop: (() => void) | null = null;
let alive = true;

// v0.62：编辑手动条目（改名 / 换路径）。一次只编辑一条，面板与添加面板互斥。
const editing = ref(false);
const editId = ref<number | null>(null);
const editName = ref("");
const editTarget = ref("");
const editError = ref("");
const editBusy = ref(false);
const editNameEl = ref<HTMLInputElement | null>(null);
const editTargetEl = ref<HTMLInputElement | null>(null);
const editTitle = ref("");
// v0.100：编辑面板也带启动参数 / 工作目录。
const editArgs = ref("");
const editDir = ref("");

// v0.97：自定义小面板（改名 / 置顶 / 隐藏 / 恢复），一次只对一条。
const custom = ref<AppItem | null>(null);
const customAlias = ref("");
const customError = ref("");
const customBusy = ref(false);
const customEl = ref<HTMLInputElement | null>(null);
// v0.100：自定义面板里的启动参数 / 工作目录（扫描出来的条目也能加）。
const customArgs = ref("");
const customDir = ref("");
const customArgsEl = ref<HTMLInputElement | null>(null);

function errText(e: unknown) {
  // Tauri 的 invoke 报错带一层 "Error: " 前缀，提示里去掉。
  return String(e).replace(/^Error: /, "");
}

function say(msg: string) {
  flash.value = msg;
  clearTimeout(flashTimer);
  flashTimer = window.setTimeout(() => (flash.value = ""), 2600);
}

/** 拖拽导入失败 / 跳过的文件：显示在添加面板下面，8 秒后自己收起。 */
function noteSkips(list: AppAddSkip[]) {
  skips.value = list.slice(0, 6);
  clearTimeout(skipsTimer);
  skipsTimer = window.setTimeout(() => (skips.value = []), 8000);
}

async function load() {
  loading.value = true;
  try {
    all.value = await invoke<AppItem[]>("app_list", { limit: 1000 });
    hiddenApps.value = await invoke<AppItem[]>("app_hidden_list");
    ensureIcons([...all.value, ...hiddenApps.value].map((a) => a.id));
    // v0.100：手动添加面板的占位与提示按平台给（以 app_info.os 为准；拿不到时保持原值）。
    try {
      const info = await invoke<{ os?: string }>("app_info");
      os.value = manualOs(info?.os);
    } catch {
      // app_info 失败不影响速达列表。
    }
    // 自定义面板对着的那条如果被藏起来 / 移除了，就收起来。
    if (custom.value) {
      const still = [...all.value, ...hiddenApps.value].find((x) => x.id === custom.value!.id);
      if (still) custom.value = still;
      else custom.value = null;
    }
    if (!hiddenApps.value.length) showHidden.value = false;
    // v0.62：正在编辑的条目如果已经不在列表里（被别处删了），就把编辑面板收起来。
    if (editing.value && editId.value !== null && !all.value.some((x) => x.id === editId.value)) {
      editing.value = false;
      editId.value = null;
      editError.value = "";
    }
  } catch (e) {
    say(`读取失败：${errText(e)}`);
  } finally {
    loading.value = false;
  }
}

onMounted(async () => {
  await load();
  searchBox.value?.focus();
  if (inTauri) {
    try {
      const { getCurrentWebview } = await import("@tauri-apps/api/webview");
      const un = await getCurrentWebview().onDragDropEvent((ev) => {
        if (!alive || !rootEl.value) return;
        const p = ev.payload;
        if (p.type === "leave") {
          dragOver.value = false;
          return;
        }
        // position 是物理像素；拿 .apps 的 CSS 矩形 × devicePixelRatio 比，判断是否拖在这一页上。
        const r = rootEl.value.getBoundingClientRect();
        const k = window.devicePixelRatio || 1;
        const pos = p.position;
        const inside = pos.x >= r.left * k && pos.x <= r.right * k && pos.y >= r.top * k && pos.y <= r.bottom * k;
        if (p.type === "enter" || p.type === "over") {
          dragOver.value = inside && (p.type === "over" || !!p.paths.length);
        } else if (p.type === "drop") {
          dragOver.value = false;
          if (inside) void importDropped(p.paths);
        }
      });
      if (alive) unDragDrop = un;
      else void un();
    } catch {
      // 拿不到拖拽通道时手动添加仍可用。
    }
  }
});

async function scan() {
  if (scanning.value) return;
  scanning.value = true;
  try {
    const [found, added] = await invoke<[number, number]>("app_scan");
    await load();
    bumpApps();
    say(found === 0 ? "开始菜单里没找到快捷方式" : `扫描完成：找到 ${found} 个，新增 ${added} 个`);
  } catch (e) {
    say(`扫描失败：${errText(e)}`);
  } finally {
    scanning.value = false;
  }
}

function openAdd(prefill = "") {
  addError.value = "";
  if (editing.value && !editBusy.value) closeEdit();
  if (!adding.value) {
    addName.value = "";
    addTarget.value = prefill;
    // v0.100：每次打开都从空的可选启动设置开始，避免把上一条的参数带过来。
    addArgs.value = "";
    addDir.value = "";
  }
  adding.value = true;
  removeFor.value = null;
  window.setTimeout(() => (prefill ? addNameEl.value : addTargetEl.value)?.focus(), 0);
}

function closeAdd() {
  if (addBusy.value) return;
  adding.value = false;
  addError.value = "";
  skips.value = [];
}

async function submitAdd() {
  if (addBusy.value) return;
  const target = addTarget.value.trim();
  const name = addName.value.trim();
  if (!target) {
    addError.value = "还没有填程序路径";
    addTargetEl.value?.focus();
    return;
  }
  addBusy.value = true;
  addError.value = "";
  skips.value = [];
  try {
    // v0.100：args / work_dir 是可选的启动参数与工作目录（空串由后端存成 null）。
    const got = await invoke<AppItem>("app_add", {
      name: name || null,
      target,
      args: addArgs.value.trim(),
      work_dir: addDir.value.trim(),
    });
    await load();
    adding.value = false;
    bumpApps();
    say(`已添加「${got.name}」`);
  } catch (e) {
    addError.value = errText(e);
  } finally {
    addBusy.value = false;
  }
}

/** v0.62：打开编辑面板，回填这条当前的显示名字与启动路径。 */
function openEdit(a: AppItem) {
  if (a.kind !== "manual" || editBusy.value) return;
  adding.value = false;
  skips.value = [];
  removeFor.value = null;
  editError.value = "";
  editId.value = a.id;
  editTitle.value = a.name;
  editName.value = a.name;
  editTarget.value = a.target;
  // v0.100：回填这条已登记的启动参数与工作目录。
  editArgs.value = a.launch_args ?? "";
  editDir.value = a.launch_dir ?? "";
  editing.value = true;
  custom.value = null;
  // 打开就把名字全选：直接键入就是改名，不用先清空。
  window.setTimeout(() => {
    const el = editNameEl.value || editTargetEl.value;
    el?.focus();
    el?.select();
  }, 0);
}

function closeEdit() {
  if (editBusy.value) return;
  editing.value = false;
  editId.value = null;
  editError.value = "";
}

async function submitEdit() {
  if (editBusy.value || editId.value === null) return;
  const id = editId.value;
  const src = all.value.find((x) => x.id === id);
  if (!src) {
    editError.value = "这条应用已经不在列表里了";
    return;
  }
  const name = editName.value.trim();
  if (!name) {
    editError.value = "应用名字不能为空";
    editNameEl.value?.focus();
    return;
  }
  const target = editTarget.value.trim();
  if (!target) {
    editError.value = "还没有填程序路径";
    editTargetEl.value?.focus();
    return;
  }
  const oldName = src.name;
  const oldTarget = src.target;
  // v0.100：启动参数与工作目录按 trim 后的值比较，没填与空串等价。
  const args = editArgs.value.trim();
  const workDir = editDir.value.trim();
  const oldArgs = (src.launch_args ?? "").trim();
  const oldDir = (src.launch_dir ?? "").trim();
  // 什么都没改：不写库，直接收起。
  if (
    name === oldName &&
    target.toLowerCase() === oldTarget.toLowerCase() &&
    args === oldArgs &&
    workDir === oldDir
  ) {
    editing.value = false;
    editId.value = null;
    editError.value = "";
    say("没有改动");
    return;
  }
  editBusy.value = true;
  editError.value = "";
  try {
    const got = await invoke<AppItem>("app_update", { id, name, target, args, work_dir: workDir });
    await load();
    // 换了路径：这个 id 的图标要按新目标重取（旧缓存是旧路径的图标）。
    if (got.target.toLowerCase() !== oldTarget.toLowerCase()) refreshIcons([id]);
    editing.value = false;
    editId.value = null;
    bumpApps();
    if (got.target.toLowerCase() !== oldTarget.toLowerCase()) say(`已更新「${got.name}」· 换到新路径`);
    else if (got.name !== oldName) say(`已把「${oldName}」改名为「${got.name}」`);
    else if (args !== oldArgs || workDir !== oldDir) say(`已更新「${got.name}」的启动设置`);
    else say(`已更新「${got.name}」`);
  } catch (e) {
    editError.value = errText(e);
  } finally {
    editBusy.value = false;
  }
}

async function removeOne(a: AppItem) {
  if (removing.value) return;
  if (removeFor.value !== a.id) {
    removeFor.value = a.id;
    clearTimeout(removeTimer);
    removeTimer = window.setTimeout(() => {
      if (removeFor.value === a.id) removeFor.value = null;
    }, 5000);
    return;
  }
  clearTimeout(removeTimer);
  removing.value = true;
  try {
    await invoke<AppItem>("app_remove", { id: a.id });
    removeFor.value = null;
    say(`已移除「${a.name}」· 程序文件还在磁盘上`);
    await load();
    bumpApps();
  } catch (e) {
    say(`移除失败：${errText(e)}`);
  } finally {
    removing.value = false;
  }
}

/** 拖拽进来的文件（v0.59）：交给后端逐个登记，加上的与跳过的都报出来。 */
async function importDropped(paths: string[]) {
  if (!paths.length) return;
  try {
    const out = await invoke<AppImportOutcome>("app_import_paths", { paths });
    await load();
    bumpApps();
    if (out.added.length) say(`已添加 ${out.added.length} 个应用${out.skipped.length ? ` · 跳过 ${out.skipped.length} 个` : ""}`);
    else if (out.skipped.length) say(`没加上：${out.skipped[0].reason}${out.skipped.length > 1 ? `（还有 ${out.skipped.length - 1} 个）` : ""}`);
    if (out.skipped.length) noteSkips(out.skipped);
  } catch (e) {
    say(`导入失败：${errText(e)}`);
  }
}

/** v0.97：打开自定义面板，回填当前别名（或空，表示还没改过名）。 */
function openCustom(a: AppItem) {
  if (customBusy.value) return;
  adding.value = false;
  editing.value = false;
  removeFor.value = null;
  customError.value = "";
  custom.value = a;
  customAlias.value = hasAlias(a) ? displayName(a) : "";
  // v0.100：回填启动参数与工作目录（没有就是空串，保存时留空 = 不改）。
  customArgs.value = a.launch_args ?? "";
  customDir.value = a.launch_dir ?? "";
  window.setTimeout(() => {
    customEl.value?.focus();
    customEl.value?.select();
  }, 0);
}

function closeCustom() {
  if (customBusy.value) return;
  custom.value = null;
  customError.value = "";
}

/** 调 app_customize：后端返回更新后的整条，按它刷新本地的 all / hidden 两份列表。 */
async function patchCustom(
  a: AppItem,
  patch: { alias?: string | null; pinned?: boolean; hidden?: boolean; args?: string | null; work_dir?: string | null },
) {
  const got = await invoke<AppItem>("app_customize", { id: a.id, ...patch });
  // 原地改引用里的那条（all 或 hiddenApps），避免等 load 的闪烁。
  const swap = (list: AppItem[]) => {
    const i = list.findIndex((x) => x.id === got.id);
    if (i < 0) return false;
    if (got.hidden) list.splice(i, 1);
    else list[i] = got;
    return true;
  };
  if (got.hidden) {
    if (!swap(all.value)) swap(hiddenApps.value);
    if (!hiddenApps.value.some((x) => x.id === got.id)) hiddenApps.value.push(got);
    hiddenApps.value.sort(appOrder);
  } else {
    // 恢复：先从隐藏列表里拿掉，再更新 / 补进 all。之前 swap 只改了 hiddenApps 的同位槽位却没删，
    // 结果「已隐藏 N」永远多一条、把同一个应用漏出隐藏区。
    hiddenApps.value = hiddenApps.value.filter((x) => x.id !== got.id);
    swap(all.value);
    if (!all.value.some((x) => x.id === got.id)) all.value.push(got);
    all.value.sort(appOrder);
    if (!hiddenApps.value.length) showHidden.value = false;
  }
  custom.value = got;
  bumpApps();
  return got;
}

async function submitCustom() {
  if (customBusy.value || !custom.value) return;
  const a = custom.value;
  const cleaned = cleanAlias(customAlias.value);
  if (!cleaned.ok) {
    customError.value = cleaned.error;
    customEl.value?.focus();
    return;
  }
  // 清空输入 = 回到原名（后端把空串 / 等于原名的都存成 null）。
  const want = cleaned.value === "" || cleaned.value === a.name ? null : cleaned.value;
  const old = hasAlias(a) ? displayName(a) : null;
  if (want === old) {
    custom.value = null;
    customError.value = "";
    say("没有改动");
    return;
  }
  customBusy.value = true;
  customError.value = "";
  try {
    // 清别名必须传空串：后端 alias 是 Option 参数，传 null 会被当成「没传」保持原样。
    const got = await patchCustom(a, { alias: want ?? "" });
    custom.value = null;
    if (want === null) say(`已恢复原名「${got.name}」`);
    else say(`已把「${got.name}」显示为「${displayName(got)}」`);
  } catch (e) {
    customError.value = errText(e);
  } finally {
    customBusy.value = false;
  }
}

/** v0.100：只保存启动设置（启动参数 / 工作目录）。扫描出来的条目也能加——给绿色软件或 Office 快捷方式带上 --portable 之类。 */
async function submitLaunch() {
  if (customBusy.value || !custom.value) return;
  const a = custom.value;
  const args = customArgs.value.trim();
  const workDir = customDir.value.trim();
  const oldArgs = (a.launch_args ?? "").trim();
  const oldDir = (a.launch_dir ?? "").trim();
  if (args === oldArgs && workDir === oldDir) {
    custom.value = null;
    customError.value = "";
    say("没有改动");
    return;
  }
  customBusy.value = true;
  customError.value = "";
  try {
    // 清空必须传空串：args / work_dir 是 Option 参数，传 null 会被当成「没传」保持原样。
    const got = await patchCustom(a, { args, work_dir: workDir });
    custom.value = null;
    const badge = launchBadge(got);
    say(badge ? `已保存「${displayName(got)}」的启动设置 · ${badge}` : `已清空「${displayName(got)}」的启动设置`);
  } catch (e) {
    customError.value = errText(e);
  } finally {
    customBusy.value = false;
  }
}

async function togglePin(a: AppItem) {
  if (customBusy.value) return;
  customBusy.value = true;
  customError.value = "";
  try {
    const got = await patchCustom(a, { pinned: !a.pinned });
    say(got.pinned ? `已置顶「${displayName(got)}」· 排在全部与首屏最前` : `已取消置顶「${displayName(got)}」`);
  } catch (e) {
    if (custom.value) customError.value = errText(e);
    else say(`置顶失败：${errText(e)}`);
  } finally {
    customBusy.value = false;
  }
}

async function hideApp(a: AppItem) {
  if (customBusy.value) return;
  customBusy.value = true;
  customError.value = "";
  try {
    const got = await invoke<AppItem>("app_customize", { id: a.id, hidden: true });
    all.value = all.value.filter((x) => x.id !== got.id);
    if (!hiddenApps.value.some((x) => x.id === got.id)) hiddenApps.value.push(got);
    hiddenApps.value.sort(appOrder);
    if (custom.value?.id === got.id) custom.value = null;
    bumpApps();
    say(`已隐藏「${displayName(got)}」· 在「已隐藏 ${hiddenApps.value.length}」里可以恢复`);
  } catch (e) {
    say(`隐藏失败：${errText(e)}`);
  } finally {
    customBusy.value = false;
  }
}

async function restoreApp(a: AppItem) {
  if (customBusy.value) return;
  customBusy.value = true;
  customError.value = "";
  try {
    const got = await patchCustom(a, { hidden: false });
    say(`已恢复「${displayName(got)}」`);
  } catch (e) {
    say(`恢复失败：${errText(e)}`);
  } finally {
    customBusy.value = false;
  }
}

async function press(a: AppItem) {
  if (busy.value) return;
  busy.value = true;
  try {
    // v0.60：已经在运行就切到前台——不算一次启动，计数也不动（与 Rust 同一口径）。
    const res = await invoke<AppLaunch>("app_launch", { id: a.id });
    const shownName = displayName(a);
    if (res && res.switched) {
      say("已切到 " + shownName + (res.window_title ? "「" + res.window_title + "」" : ""));
      return;
    }
    say(`已打开 ${shownName}`);
    // 卡片是带图标的副本，计次要写回 all 里那条源数据，常用区才会立刻重排（v0.59 修）。
    const src = all.value.find((x) => x.id === a.id);
    if (src) {
      src.launch_count += 1;
      src.last_launched_at = Date.now();
      all.value.sort(appOrder);
    }
    bumpApps();
    // 隐藏区里点开的（常用区）也要同步，下次展开看到的就是新计数。
    const hid = hiddenApps.value.find((x) => x.id === a.id);
    if (hid) {
      hid.launch_count += 1;
      hid.last_launched_at = Date.now();
    }
  } catch (e) {
    say(errText(e));
  } finally {
    busy.value = false;
  }
}

/** 分类 tab：只列真正有 2 个以上应用的分类，否则一排「其他」很吵。 */
const cats = computed(() => {
  const m = new Map<string, number>();
  for (const a of all.value) {
    const k = (a.category || "").trim();
    if (!k) continue;
    m.set(k, (m.get(k) ?? 0) + 1);
  }
  return [...m.entries()]
    .filter(([, n]) => n >= 2)
    .sort((a, b) => b[1] - a[1])
    .slice(0, 6)
    .map(([k, n]) => ({ key: k, n }));
});

const shown = computed(() => {
  const q = query.value.trim().toLowerCase();
  return all.value
    .filter((a) => (cat.value === "__all__" ? true : (a.category || "").trim() === cat.value))
    .filter((a) => {
      if (!q) return true;
      // v0.97：改名之后，别名、原名、路径任一处命中都能搜到。
      return displayName(a).toLowerCase().includes(q) || a.name.toLowerCase().includes(q) || a.target.toLowerCase().includes(q);
    })
    .sort(appOrder);
});

/** 已隐藏区：跟着搜索词过滤（没有搜索词就全显示）。 */
const shownHidden = computed(() => {
  const q = query.value.trim().toLowerCase();
  return withIcons(
    hiddenApps.value.filter((a) => {
      if (!q) return true;
      return displayName(a).toLowerCase().includes(q) || a.name.toLowerCase().includes(q) || a.target.toLowerCase().includes(q);
    }),
  );
});

// 常用区：按启动次数取前 8，只在「无搜索、无分类」时显示——搜索时不该再有第二个列表。
const recentIds = computed(() =>
  query.value.trim() || cat.value !== "__all__"
    ? []
    : [...all.value]
        .filter((a) => a.launch_count > 0)
        .sort((a, b) => b.launch_count - a.launch_count || (b.last_launched_at ?? 0) - (a.last_launched_at ?? 0))
        .slice(0, 8)
        .map((a) => a.id),
);
// 隐藏区里的也能在「暂停」时一眼看到；打开「已隐藏」时一并列在常用之后（见模板）。

/** 图标是异步到的：这里读一下 iconVersion，它一变这两个列表就重算。 */
const withIcons = (list: AppItem[]) => {
  void iconVersion.value;
  return list.map((a) => ({ ...a, icon: iconOf(a.id) }));
};
const recent = computed(() => withIcons(all.value.filter((a) => recentIds.value.includes(a.id))));
const shownNoRecent = computed(() => withIcons(shown.value.filter((a) => !recentIds.value.includes(a.id))));

watch(query, () => {
  // 搜索跨分类：打字时就该看到全部命中，而不是被当前 tab 卡住。
  if (query.value.trim()) cat.value = "__all__";
});

onBeforeUnmount(() => {
  alive = false;
  clearTimeout(flashTimer);
  clearTimeout(removeTimer);
  clearTimeout(skipsTimer);
  const un = unDragDrop;
  unDragDrop = null;
  try {
    void un?.();
  } catch {
    // 已经卸载时 unlisten 失败无所谓。
  }
});

function onEnter() {
  const first = shown.value[0];
  if (first) press(first);
}

function hue(name: string) {
  let h = 0;
  for (let i = 0; i < name.length; i++) h = (h * 31 + name.charCodeAt(i)) % 360;
  return h;
}
function initial(name: string) {
  const t = name.trim();
  return /^[a-zA-Z]/.test(t) ? t[0].toUpperCase() : t.slice(0, 1);
}
function meta(a: AppItem) {
  const bits: string[] = [];
  if (a.launch_count > 0) bits.push(`${a.launch_count} 次`);
  if (a.last_launched_at) bits.push(ago(a.last_launched_at));
  return bits.join(" · ") || "还没打开过";
}
/** v0.97：卡片标题 / 无障碍说明统一用显示名。 */
function shownName(a: AppItem) {
  return displayName(a);
}
function cardTitle(a: AppItem) {
  const bits = [displayName(a)];
  if (hasAlias(a)) bits.push(`原名：${a.name}`);
  bits.push(a.target);
  // v0.100：带启动参数 / 指定工作目录的条目，在悬浮提示里把设置也写出来。
  bits.push(...launchNote(a));
  return bits.join("\n");
}
</script>

<template>
  <div ref="rootEl" class="apps" :class="{ 'drag-over': dragOver }">
    <header class="top">
      <div class="lhs">
        <h1>速达</h1>
        <span class="cnt">{{ all.length }} 个应用</span>
        <span v-if="hiddenApps.length" class="cnt hidcnt">已隐藏 {{ hiddenApps.length }}</span>
      </div>
      <div class="rhs">
        <input
          ref="searchBox"
          v-model="query"
          class="q"
          placeholder="搜索应用…（回车打开第一个）"
          spellcheck="false"
          @keydown.enter="onEnter"
          @keydown.esc="query = ''"
        />
        <button class="ghost" :class="{ on: adding }" :title="adding ? '收起添加面板' : '登记一个开始菜单扫不到的程序'" @click="adding ? closeAdd() : openAdd()">
          {{ adding ? "收起" : "＋ 添加应用" }}
        </button>
        <button class="ghost" :disabled="scanning" @click="scan">
          {{ scanning ? "扫描中…" : "扫描开始菜单" }}
        </button>
      </div>
    </header>

    <section v-if="adding" class="addbox" aria-label="手动添加应用">
      <div class="addrow">
        <label class="addf grow">
          <span>程序路径</span>
          <input
            ref="addTargetEl"
            v-model="addTarget"
            class="fld"
            data-add-target
            :placeholder="tip.pathPlaceholder"
            spellcheck="false"
            autocomplete="off"
            @keydown.enter="submitAdd"
            @keydown.esc="closeAdd"
          />
        </label>
        <label class="addf nmf">
          <span>显示名字<em>可不填</em></span>
          <input
            ref="addNameEl"
            v-model="addName"
            class="fld"
            data-add-name
            :placeholder="tip.namePlaceholder"
            maxlength="40"
            spellcheck="false"
            autocomplete="off"
            @keydown.enter="submitAdd"
            @keydown.esc="closeAdd"
          />
        </label>
        <button class="mini pri" data-add-submit :disabled="addBusy" @click="submitAdd">{{ addBusy ? "添加中…" : "添加" }}</button>
      </div>
      <div class="addrow adv">
        <label class="addf grow">
          <span>启动参数<em>绿色软件常用，可不填</em></span>
          <input
            v-model="addArgs"
            class="fld"
            data-add-args
            :placeholder="tip.argsPlaceholder"
            maxlength="1000"
            spellcheck="false"
            autocomplete="off"
            @keydown.enter="submitAdd"
            @keydown.esc="closeAdd"
          />
        </label>
        <label class="addf grow">
          <span>工作目录<em>可不填，留空用程序所在目录</em></span>
          <input
            v-model="addDir"
            class="fld"
            data-add-dir
            :placeholder="tip.dirPlaceholder"
            maxlength="500"
            spellcheck="false"
            autocomplete="off"
            @keydown.enter="submitAdd"
            @keydown.esc="closeAdd"
          />
        </label>
      </div>
      <p v-if="addError" class="adderr">{{ addError }}</p>
      <p v-else class="addhint">{{ tip.hint }} 启动参数与工作目录可不填；带空格的路径或参数用双引号包住。</p>
    </section>

    <section v-if="editing" class="addbox editbox" aria-label="编辑手动添加的应用">
      <div class="addrow">
        <label class="addf nmf">
          <span>显示名字<em>正在编辑「{{ editTitle }}」</em></span>
          <input
            ref="editNameEl"
            v-model="editName"
            class="fld"
            data-edit-name
            :placeholder="tip.namePlaceholder"
            maxlength="40"
            spellcheck="false"
            autocomplete="off"
            @keydown.enter="submitEdit"
            @keydown.esc="closeEdit"
          />
        </label>
        <label class="addf grow">
          <span>程序路径</span>
          <input
            ref="editTargetEl"
            v-model="editTarget"
            class="fld"
            data-edit-target
            :placeholder="tip.pathPlaceholder"
            spellcheck="false"
            autocomplete="off"
            @keydown.enter="submitEdit"
            @keydown.esc="closeEdit"
          />
        </label>
        <button class="mini pri" data-edit-save :disabled="editBusy" @click="submitEdit">{{ editBusy ? "保存中…" : "保存" }}</button>
        <button class="mini" data-edit-cancel :disabled="editBusy" @click="closeEdit">取消</button>
      </div>
      <div class="addrow adv">
        <label class="addf grow">
          <span>启动参数<em>可不填</em></span>
          <input
            v-model="editArgs"
            class="fld"
            data-edit-args
            :placeholder="tip.argsPlaceholder"
            maxlength="1000"
            spellcheck="false"
            autocomplete="off"
            @keydown.enter="submitEdit"
            @keydown.esc="closeEdit"
          />
        </label>
        <label class="addf grow">
          <span>工作目录<em>可不填</em></span>
          <input
            v-model="editDir"
            class="fld"
            data-edit-dir
            :placeholder="tip.dirPlaceholder"
            maxlength="500"
            spellcheck="false"
            autocomplete="off"
            @keydown.enter="submitEdit"
            @keydown.esc="closeEdit"
          />
        </label>
      </div>
      <p v-if="editError" class="adderr">{{ editError }}</p>
      <p v-else class="addhint">{{ tip.editHint }}</p>
    </section>

    <section v-if="custom" class="addbox custombox" aria-label="自定义应用">
      <div class="addrow">
        <label class="addf grow">
          <span>显示名字<em>正在自定义「{{ shownName(custom) }}」</em></span>
          <input
            ref="customEl"
            v-model="customAlias"
            class="fld"
            placeholder="留空保存 = 回到原名"
            maxlength="40"
            spellcheck="false"
            autocomplete="off"
            data-custom-input
            @keydown.enter="submitCustom"
            @keydown.esc="closeCustom"
          />
        </label>
        <button class="mini pri" :disabled="customBusy" data-custom-save @click="submitCustom">{{ customBusy ? "保存中…" : "保存名字" }}</button>
        <button class="mini" :class="{ on: custom.pinned }" :disabled="customBusy" data-custom-pin :title="custom.pinned ? '取消置顶' : '置顶：排到全部与首屏速达卡最前'" @click="togglePin(custom)">
          {{ custom.pinned ? "★ 取消置顶" : "☆ 置顶" }}
        </button>
        <button class="mini" :disabled="customBusy" data-custom-hide title="从全部 / 常用 / 停靠栏里收起，可在「已隐藏」恢复" @click="hideApp(custom)">隐藏</button>
        <button class="mini" :disabled="customBusy" data-custom-close @click="closeCustom">取消</button>
      </div>
      <div class="addrow adv">
        <label class="addf grow">
          <span>启动参数<em>绿色软件常带 --portable 之类；扫描出来的条目也能加</em></span>
          <input
            ref="customArgsEl"
            v-model="customArgs"
            class="fld"
            data-custom-args
            :placeholder="tip.argsPlaceholder"
            maxlength="1000"
            spellcheck="false"
            autocomplete="off"
            @keydown.enter="submitLaunch"
            @keydown.esc="closeCustom"
          />
        </label>
        <label class="addf grow">
          <span>工作目录<em>留空 = 用程序自己的目录</em></span>
          <input
            v-model="customDir"
            class="fld"
            data-custom-dir
            :placeholder="tip.dirPlaceholder"
            maxlength="500"
            spellcheck="false"
            autocomplete="off"
            @keydown.enter="submitLaunch"
            @keydown.esc="closeCustom"
          />
        </label>
        <button class="mini pri" :disabled="customBusy" data-custom-launch @click="submitLaunch">{{ customBusy ? "保存中…" : "保存启动设置" }}</button>
      </div>
      <p v-if="customError" class="adderr">{{ customError }}</p>
      <p v-else class="addhint">显示名只是界面上的叫法：原名、启动次数、图标与路径都不动；留空保存就回到原名。置顶会排到「全部」与首屏速达卡最前；隐藏后不占常用与停靠栏，随时能在页面底部「已隐藏」里恢复。启动参数与工作目录保存后，下次点开会按这里的设置启动（参数追加在程序自带参数之后）。按 Esc 收起。</p>
    </section>

    <div v-if="skips.length" class="skips">
      <p v-for="(s, i) in skips" :key="i">
        <b>{{ s.path.split(/[\\/]/).pop() }}</b><span>{{ s.reason }}</span>
      </p>
    </div>

    <div v-if="cats.length && !query.trim()" class="tabs">
      <button class="tab" :class="{ on: cat === '__all__' }" @click="cat = '__all__'">全部</button>
      <button v-for="c in cats" :key="c.key" class="tab" :class="{ on: cat === c.key }" @click="cat = c.key">
        {{ c.key }}<span class="n">{{ c.n }}</span>
      </button>
    </div>

    <div class="scroll">
      <section v-if="recent.length" class="block">
        <h2>常用</h2>
        <div class="grid">
          <div v-for="a in recent" :key="a.id" class="appw" :data-app="a.id" :data-pinned="a.pinned ? '1' : '0'">
            <button class="app" :title="cardTitle(a)" @click="press(a)">
              <img v-if="a.icon" class="ico img" :src="a.icon" alt="" draggable="false" />
              <span v-else class="ico" :style="{ '--h': hue(a.name) }">{{ initial(a.name) }}</span>
              <span class="nm">{{ shownName(a) }}</span>
              <span class="sub">{{ a.launch_count }} 次</span>
              <span v-if="launchBadge(a)" class="lbadge" data-lbadge :title="launchNote(a).join('\n')">{{ launchBadge(a) }}</span>
            </button>
            <span v-if="a.pinned" class="pinmark" title="已置顶">★</span>
            <div class="appacts">
              <button class="appbtn" :class="{ on: custom && custom.id === a.id }" data-act="custom" :title="'自定义：改名 / 启动参数 / 置顶 / 隐藏'" aria-label="自定义应用" @click="openCustom(a)">⋯</button>
              <template v-if="a.kind === 'manual'">
                <button class="appbtn" :class="{ on: editing && editId === a.id }" data-act="edit" title="编辑路径：手动添加的应用可换路径" aria-label="编辑手动添加的应用" @click="openEdit(a)">✎</button>
                <button class="appbtn del" :class="{ armed: removeFor === a.id }" data-act="remove" :title="removeFor === a.id ? '再点一次确认移除（只删登记，不删文件）' : '移除手动添加的应用'" @click="removeOne(a)">{{ removeFor === a.id ? (removing ? "…" : "确认？") : "×" }}</button>
              </template>
            </div>
          </div>
        </div>
      </section>

      <section class="block">
        <h2 v-if="recent.length">全部</h2>
        <div v-if="shownNoRecent.length" class="grid">
          <div v-for="a in shownNoRecent" :key="a.id" class="appw" :data-app="a.id" :data-pinned="a.pinned ? '1' : '0'">
            <button class="app" :title="cardTitle(a)" @click="press(a)">
              <img v-if="a.icon" class="ico img" :src="a.icon" alt="" draggable="false" />
              <span v-else class="ico" :style="{ '--h': hue(a.name) }">{{ initial(a.name) }}</span>
              <span class="nm">{{ shownName(a) }}</span>
              <span class="sub">{{ meta(a) }}</span>
              <span v-if="launchBadge(a)" class="lbadge" data-lbadge :title="launchNote(a).join('\n')">{{ launchBadge(a) }}</span>
            </button>
            <span v-if="a.pinned" class="pinmark" title="已置顶">★</span>
            <div class="appacts">
              <button class="appbtn" :class="{ on: custom && custom.id === a.id }" data-act="custom" :title="'自定义：改名 / 启动参数 / 置顶 / 隐藏'" aria-label="自定义应用" @click="openCustom(a)">⋯</button>
              <template v-if="a.kind === 'manual'">
                <button class="appbtn" :class="{ on: editing && editId === a.id }" data-act="edit" title="编辑路径：手动添加的应用可换路径" aria-label="编辑手动添加的应用" @click="openEdit(a)">✎</button>
                <button class="appbtn del" :class="{ armed: removeFor === a.id }" data-act="remove" :title="removeFor === a.id ? '再点一次确认移除（只删登记，不删文件）' : '移除手动添加的应用'" @click="removeOne(a)">{{ removeFor === a.id ? (removing ? "…" : "确认？") : "×" }}</button>
              </template>
            </div>
          </div>
        </div>
        <p v-else-if="loading" class="hint">读取中…</p>
        <p v-else-if="!all.length" class="hint">
          还没有应用。点右上角「扫描开始菜单」，Helm 会读取开始菜单里的快捷方式——只读，不装任何东西。扫不到的绿色软件可以点「添加应用」或把程序文件拖进来。
        </p>
        <p v-else-if="!shown.length" class="hint">没有匹配「{{ query }}」的应用。</p>
      </section>

      <section v-if="hiddenApps.length" class="block hidden-block">
        <button class="hidden-toggle" :aria-expanded="showHidden" @click="showHidden = !showHidden">
          <span class="ht-title">已隐藏</span><span class="ht-n">{{ hiddenApps.length }}</span>
          <span class="ht-act">{{ showHidden ? "收起" : "展开 · 恢复或点开" }}</span>
        </button>
        <template v-if="showHidden">
          <div v-if="shownHidden.length" class="grid">
            <div v-for="a in shownHidden" :key="a.id" class="appw hid" :data-app="a.id">
              <button class="app" :title="cardTitle(a)" @click="press(a)">
                <img v-if="a.icon" class="ico img" :src="a.icon" alt="" draggable="false" />
                <span v-else class="ico" :style="{ '--h': hue(a.name) }">{{ initial(a.name) }}</span>
                <span class="nm">{{ shownName(a) }}</span>
                <span class="sub">{{ meta(a) }}</span>
                <span v-if="launchBadge(a)" class="lbadge" data-lbadge :title="launchNote(a).join('\n')">{{ launchBadge(a) }}</span>
              </button>
              <div class="appacts">
                <button class="appbtn wide" data-act="restore" title="恢复到速达" @click="restoreApp(a)">恢复</button>
              </div>
            </div>
          </div>
          <p v-else class="hint">已隐藏里没有匹配「{{ query }}」的应用。</p>
        </template>
      </section>
    </div>

    <div v-if="dragOver" class="dropveil"><span>松手：把拖进来的程序加进速达</span></div>

    <transition name="fade">
      <div v-if="flash" class="toast">{{ flash }}</div>
    </transition>
  </div>
</template>

<style scoped>
.apps {
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
  position: relative;
}
.top {
  flex: none;
  display: flex;
  align-items: center;
  gap: 16px;
  padding-bottom: 14px;
}
.lhs {
  display: flex;
  align-items: baseline;
  gap: 10px;
}
h1 {
  margin: 0;
  font-family: var(--display);
  font-weight: 300;
  font-size: 24px;
  letter-spacing: 0.6px;
}
.cnt {
  font-family: var(--mono);
  font-size: 9.5px;
  color: var(--faint);
}
.rhs {
  margin-left: auto;
  display: flex;
  gap: 8px;
}
.q {
  width: 300px;
  height: 30px;
  padding: 0 11px;
  border: 1px solid var(--line);
  border-radius: 9px;
  background: var(--well);
  font-size: 11.5px;
}
.q:focus {
  border-color: rgb(var(--lime-rgb) / 0.35);
}
.ghost {
  height: 30px;
  padding: 0 12px;
  border-radius: 9px;
  border: 1px solid var(--line-2);
  font-size: 11px;
  color: var(--muted);
}
.ghost:hover {
  color: var(--text);
  border-color: rgb(var(--tint-rgb) / 0.2);
}
.ghost:disabled {
  opacity: 0.55;
}

.tabs {
  flex: none;
  display: flex;
  gap: 2px;
  padding-bottom: 10px;
}
.tab {
  display: flex;
  align-items: center;
  gap: 5px;
  height: 24px;
  padding: 0 9px;
  border-radius: 7px;
  font-size: 10.5px;
  color: var(--faint);
}
.tab:hover {
  color: var(--muted);
}
.tab.on {
  background: rgb(var(--tint-rgb) / 0.06);
  color: var(--text);
}
.tab .n {
  font-family: var(--mono);
  font-size: 8.5px;
  opacity: 0.6;
}

.scroll {
  flex: 1;
  min-height: 0;
  overflow: auto;
  padding-right: 4px;
}
.block + .block {
  margin-top: 18px;
}
h2 {
  margin: 0 0 8px;
  font-family: var(--mono);
  font-size: 9px;
  font-weight: 400;
  letter-spacing: 1.2px;
  text-transform: uppercase;
  color: var(--faint);
}
.grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(104px, 1fr));
  gap: 2px;
}
.app {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 7px;
  padding: 12px 4px 10px;
  border-radius: 12px;
  min-width: 0;
  transition: background 160ms, transform 160ms;
}
.app:hover {
  background: rgb(var(--tint-rgb) / 0.04);
  transform: translateY(-2px);
}
.ico {
  width: 44px;
  height: 44px;
  border-radius: 12px;
  display: grid;
  place-items: center;
  font-family: var(--display);
  font-size: 17px;
  font-weight: 500;
  color: hsl(var(--h) 55% 82%);
  background: linear-gradient(150deg, hsl(var(--h) 45% 22%), hsl(var(--h) 40% 13%));
  border: 1px solid hsl(var(--h) 40% 30% / 0.55);
  box-shadow:  var(--shadow-card), inset 0 1px 0 rgb(var(--tint-rgb) / 0.09);
}
.ico.img {
  background: none;
  border: none;
  box-shadow: none;
  object-fit: contain;
  padding: 4px;
}
.nm {
  font-size: 10.5px;
  color: var(--muted);
  max-width: 100%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.app:hover .nm {
  color: var(--text);
}
.sub {
  font-family: var(--mono);
  font-size: 8.5px;
  color: var(--faint);
  opacity: 0.75;
  max-width: 100%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.hint {
  margin: 4px 0;
  font-size: 11.5px;
  line-height: 1.8;
  color: var(--faint);
  max-width: 62ch;
}
.toast {
  position: absolute;
  left: 50%;
  bottom: 10px;
  transform: translateX(-50%);
  padding: 7px 14px;
  border-radius: 9px;
  background: var(--surface);
  border: 1px solid var(--line-2);
  font-size: 11.5px;
  color: var(--accent-fg);
  box-shadow: var(--shadow);
}
.fade-enter-active,
.fade-leave-active {
  transition: opacity 180ms, transform 180ms;
}
.fade-enter-from,
.fade-leave-to {
  opacity: 0;
  transform: translate(-50%, 6px);
}

.ghost.on {
  color: var(--accent-fg);
  border-color: rgb(var(--lime-rgb) / 0.35);
  background: rgb(var(--lime-rgb) / 0.08);
}
/* v0.59：手动添加面板 */
.addbox {
  flex: none;
  margin-bottom: 10px;
  padding: 10px 12px 9px;
  border: 1px solid var(--line);
  border-radius: 12px;
  background: var(--well);
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.addrow {
  display: flex;
  align-items: flex-end;
  gap: 8px;
}
.addf {
  display: flex;
  flex-direction: column;
  gap: 4px;
  min-width: 0;
  font-size: 10px;
  color: var(--muted);
}
.addf.grow {
  flex: 1 1 auto;
}
/* v0.100：第二行可选启动设置（参数 / 工作目录）比第一行窄一点，避免和主按钮抢宽度 */
.addrow.adv {
  margin-top: 2px;
}
.addrow.adv .addf {
  flex: 1 1 200px;
}
.addrow.adv .mini.pri {
  align-self: flex-end;
}
/* v0.100：带启动参数 / 指定目录的卡片小标记 */
.lbadge {
  max-width: 100%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  padding: 0 5px;
  border-radius: 4px;
  background: rgb(var(--amber-rgb) / 0.12);
  color: var(--amber-fg);
  font-family: var(--mono, ui-monospace, monospace);
  font-size: 8px;
  line-height: 1.5;
  letter-spacing: 0.02em;
}
.addf.nmf {
  flex: 0 1 220px;
}
.addf em {
  font-style: normal;
  margin-left: 6px;
  font-size: 9px;
  color: var(--faint);
}
.fld {
  height: 28px;
  padding: 0 9px;
  border: 1px solid var(--line-2);
  border-radius: 8px;
  background: var(--well);
  color: var(--text);
  font-size: 11px;
  min-width: 0;
}
.fld:focus {
  border-color: rgb(var(--lime-rgb) / 0.4);
  outline: none;
}
.mini {
  height: 28px;
  padding: 0 12px;
  border-radius: 8px;
  font-size: 11px;
  color: var(--muted);
  border: 1px solid var(--line-2);
  white-space: nowrap;
}
.mini.pri {
  background: var(--lime);
  color: var(--ink);
  border-color: transparent;
  font-weight: 500;
}
.mini:disabled {
  opacity: 0.55;
}
.adderr {
  margin: 0;
  font-size: 10.5px;
  line-height: 1.6;
  color: var(--red-fg);
}
.addhint {
  margin: 0;
  font-size: 9.5px;
  line-height: 1.6;
  color: var(--faint);
}
.skips {
  flex: none;
  margin-bottom: 8px;
  padding: 6px 10px;
  border: 1px solid rgb(var(--amber-rgb) / 0.28);
  border-radius: 9px;
  background: rgb(var(--amber-rgb) / 0.06);
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.skips p {
  margin: 0;
  display: flex;
  gap: 8px;
  align-items: baseline;
  min-width: 0;
  font-size: 10px;
  line-height: 1.6;
}
.skips b {
  flex: none;
  max-width: 42%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-weight: 500;
  color: var(--amber-fg);
}
.skips span {
  min-width: 0;
  color: var(--muted);
  overflow-wrap: anywhere;
}
/* 手动添加的条目在卡片右上角带一个两段式的移除钮 */
.appw {
  position: relative;
  min-width: 0;
  display: flex;
}
.appw .app {
  flex: 1;
  min-width: 0;
}
.appx {
  position: absolute;
  top: 4px;
  right: 4px;
  height: 18px;
  min-width: 18px;
  padding: 0 5px;
  border-radius: 6px;
  border: 1px solid var(--line-2);
  background: var(--surface-menu);
  color: var(--faint);
  font-size: 10px;
  line-height: 1;
  opacity: 0;
  transition: opacity 140ms, color 140ms, background 140ms;
}
.appw:hover .appx,
.appw:focus-within .appx,
.appx.armed {
  opacity: 1;
}
.appx:hover {
  color: var(--text);
}
.appx.armed {
  color: var(--red-fg);
  border-color: rgb(var(--red-rgb) / 0.5);
  background: rgb(var(--red-rgb) / 0.16);
}
/* v0.62：手动条目多一个编辑钮（在 × 左边，同样悬停 / 聚焦 / 两段式确认时显形） */
.appw .appedit {
  position: absolute;
  top: 4px;
  right: 50px;
  height: 18px;
  min-width: 18px;
  padding: 0 5px;
  border-radius: 6px;
  border: 1px solid var(--line-2);
  background: var(--surface-menu);
  color: var(--faint);
  font-size: 10px;
  line-height: 1;
  opacity: 0;
  transition: opacity 140ms, color 140ms, background 140ms;
}
.appw:hover .appedit,
.appw:focus-within .appedit,
.appw .appedit.on {
  opacity: 1;
}
.appw .appedit:hover {
  color: var(--text);
}
.appw .appedit.on {
  color: var(--accent-fg);
  border-color: rgb(var(--lime-rgb) / 0.35);
  background: rgb(var(--lime-rgb) / 0.08);
}
/* 编辑面板沿用添加面板的样式；名字在前、路径在后 */
.editbox .addf.nmf {
  flex: 0 1 240px;
}
/* 拖拽文件到速达这一页时的提示罩 */
.apps.drag-over::after {
  content: "";
  position: absolute;
  inset: -2px;
  border-radius: 14px;
  border: 1px dashed rgb(var(--lime-rgb) / 0.55);
  background: rgb(var(--lime-rgb) / 0.05);
  pointer-events: none;
}
.dropveil {
  position: absolute;
  inset: 0;
  z-index: 5;
  display: grid;
  place-items: center;
  border-radius: 14px;
  background: rgb(5 6 10 / 0.72);
  pointer-events: none;
}
.dropveil span {
  padding: 10px 18px;
  border-radius: 12px;
  border: 1px dashed rgb(var(--lime-rgb) / 0.55);
  background: var(--surface-menu);
  box-shadow: var(--shadow-float);
  color: var(--accent-fg);
  font-size: 13px;
}
.toast {
  z-index: 6;
}
/* v0.97：速达自定义（别名 / 置顶 / 隐藏） */
.hidcnt {
  color: rgb(var(--amber-rgb));
  opacity: 0.9;
}
.custombox .mini.on {
  color: rgb(var(--amber-rgb));
  border-color: rgb(var(--amber-rgb) / 0.45);
  background: rgb(var(--amber-rgb) / 0.08);
}
.appacts {
  position: absolute;
  top: 4px;
  right: 4px;
  display: flex;
  gap: 2px;
  opacity: 0;
  transition: opacity 140ms;
}
.appw:hover .appacts,
.appw:focus-within .appacts,
.appacts:has(.on),
.appacts:has(.armed) {
  opacity: 1;
}
.appbtn {
  height: 18px;
  min-width: 18px;
  padding: 0 5px;
  border-radius: 6px;
  border: 1px solid var(--line-2);
  background: var(--surface-menu);
  color: var(--faint);
  font-size: 10px;
  line-height: 1;
  transition: opacity 140ms, color 140ms, background 140ms;
}
.appbtn:hover {
  color: var(--text);
}
.appbtn.on {
  color: var(--accent-fg);
  border-color: rgb(var(--lime-rgb) / 0.35);
  background: rgb(var(--lime-rgb) / 0.08);
}
.appbtn.del.armed {
  color: var(--red-fg);
  border-color: rgb(var(--red-rgb) / 0.5);
  background: rgb(var(--red-rgb) / 0.16);
}
.appbtn.wide {
  padding: 0 8px;
  color: var(--accent-fg);
  border-color: rgb(var(--lime-rgb) / 0.35);
}
.pinmark {
  position: absolute;
  top: 6px;
  left: 8px;
  font-size: 9px;
  line-height: 1;
  color: rgb(var(--amber-rgb));
  pointer-events: none;
}
/* 已隐藏：页面底部一块可折叠区，琥珀点一下与普通应用区分 */
.hidden-block {
  margin-top: 22px;
  padding-top: 12px;
  border-top: 1px dashed var(--line);
}
.hidden-toggle {
  display: flex;
  align-items: baseline;
  gap: 6px;
  width: 100%;
  padding: 2px 2px 8px;
  text-align: left;
  color: var(--amber-rgb);
  color: rgb(var(--amber-rgb));
}
.ht-title {
  font-family: var(--mono);
  font-size: 9px;
  letter-spacing: 0.08em;
  text-transform: uppercase;
}
.ht-n {
  font-family: var(--mono);
  font-size: 9px;
  opacity: 0.8;
}
.ht-act {
  margin-left: auto;
  font-size: 10px;
  color: var(--faint);
}
.hidden-toggle:hover .ht-act {
  color: var(--text);
}
.appw.hid .app {
  opacity: 0.72;
}
.appw.hid .app:hover {
  opacity: 1;
}
</style>
