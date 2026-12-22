// 速达的显示名与自定义（v0.97）：纯函数，浏览器预览、速达页、首屏速达卡与停靠栏共用同一口径。
//
// 后端 apps 表的 name 永远是原名（扫描出来的快捷方式名 / 手动添加时填的名字），
// alias 是用户后来改的显示名。界面上显示 displayName(a)，搜索时原名与显示名都能命中。
// 自测：node helm/app/src/lib/appDisplay.ts

export interface AppLike {
  id: number;
  name: string;
  target: string;
  category?: string | null;
  launch_count?: number;
  last_launched_at?: number | null;
  alias?: string | null;
  pinned?: boolean;
}

/** 界面与提示里该叫它什么：有非空别名就用别名，否则用原名。 */
export function displayName<T extends AppLike>(a: T): string {
  const alias = (a.alias ?? "").trim();
  return alias || a.name;
}

/** 是否被用户改过显示名（用来在界面/提示里标一下）。 */
export function hasAlias(a: AppLike): boolean {
  return displayName(a) !== a.name;
}

/** 搜索：显示名、原名、路径任一处包含都算命中（不区分大小写）。 */
export function appMatches(a: AppLike, q: string): boolean {
  const needle = q.trim().toLowerCase();
  if (!needle) return true;
  return (
    displayName(a).toLowerCase().includes(needle) ||
    a.name.toLowerCase().includes(needle) ||
    a.target.toLowerCase().includes(needle)
  );
}

/** 速达列表的排序口径（与 Rust apps::list 一致）：置顶最前，其次启动次数、最近启动、名字。 */
export function appOrder(x: AppLike, y: AppLike): number {
  const pin = Number(!!y.pinned) - Number(!!x.pinned);
  if (pin) return pin;
  const count = (y.launch_count ?? 0) - (x.launch_count ?? 0);
  if (count) return count;
  const last = (y.last_launched_at ?? 0) - (x.last_launched_at ?? 0);
  if (last) return last;
  return displayName(x).localeCompare(displayName(y));
}

/** 校验用户输入的显示名：返回 {ok, value}；空串合法（表示清掉自定义，回到原名）。 */
export function cleanAlias(raw: string): { ok: true; value: string } | { ok: false; error: string } {
  const v = raw.trim();
  if (/[\u0000-\u001f\u007f]/.test(v)) return { ok: false, error: "应用名字不能包含换行或控制字符" };
  if (v.length > 40) return { ok: false, error: "应用名字最多 40 个字" };
  return { ok: true, value: v };
}

/** 常用区取前 N：按次数、最近启动排（置顶不影响常用区的先后，只影响后端返回顺序）。 */
export function recentApps<T extends AppLike>(all: T[], n: number): T[] {
  return all
    .filter((a) => (a.launch_count ?? 0) > 0)
    .sort((x, y) => (y.launch_count ?? 0) - (x.launch_count ?? 0) || (y.last_launched_at ?? 0) - (x.last_launched_at ?? 0))
    .slice(0, n);
}

let checks = 0;
function assert(cond: unknown, msg: string) {
  checks++;
  if (!cond) throw new Error("appDisplay 自测失败：" + msg);
}
function eq<T>(got: T, want: T, msg: string) {
  checks++;
  if (got !== want) throw new Error("appDisplay 自测失败：" + msg + "（期望 " + JSON.stringify(want) + "，实际 " + JSON.stringify(got) + "）");
}

const base = { id: 1, name: "Visual Studio Code", target: "C:\\x\\Code.exe", launch_count: 3, last_launched_at: 100 };
assert(displayName(base) === "Visual Studio Code", "没别名用原名");
eq(displayName({ ...base, alias: "  编辑器  " }), "编辑器", "别名去首尾空白后显示");
eq(displayName({ ...base, alias: "   " }), "Visual Studio Code", "空白别名等于没改");
eq(displayName({ ...base, alias: null }), "Visual Studio Code", "null 别名用原名");
assert(!hasAlias(base) && !hasAlias({ ...base, alias: "" }), "未改名");
assert(hasAlias({ ...base, alias: "编辑器" }), "改过名");
assert(appMatches({ ...base, alias: "编辑器" }, "编辑"), "别名可搜");
assert(appMatches({ ...base, alias: "编辑器" }, "code"), "改名后原名仍可搜");
assert(appMatches({ ...base, alias: "编辑器" }, "CODE.EXE"), "路径可搜且不区分大小写");
assert(appMatches({ ...base, alias: "编辑器" }, "  "), "空查询命中");
assert(!appMatches({ ...base, alias: "编辑器" }, "微信"), "不相关不命中");
const list: AppLike[] = [
  { id: 1, name: "b", target: "b", launch_count: 5 },
  { id: 2, name: "a", target: "a", launch_count: 2, pinned: true },
  { id: 3, name: "c", target: "c", launch_count: 5, last_launched_at: 99 },
  { id: 4, name: "d", target: "d", launch_count: 5, last_launched_at: 100 },
];
eq([...list].sort(appOrder).map((x) => x.id).join(","), "2,4,3,1", "置顶最前，次数同看最近启动");
eq(appOrder({ id: 1, name: "z", target: "" }, { id: 2, name: "a", target: "" }), 1, "都为零时按名字（z 排在 a 后）");
assert(recentApps(list, 2).map((x) => x.id).join(",") === "4,3", "常用取最近启动最多的前 2");
assert(recentApps([{ id: 1, name: "n", target: "n" }], 8).length === 0, "没打开过的不进常用");
eq(cleanAlias("  新名字 ").ok && (cleanAlias("  新名字 ") as { ok: true; value: string }).value, "新名字", "清理首尾空白");
assert(cleanAlias("").ok && (cleanAlias("") as { ok: true; value: string }).value === "", "空串合法=清掉别名");
assert(!cleanAlias("a\nb").ok, "控制字符拒绝");
assert(!cleanAlias("名".repeat(41)).ok, "超 40 字拒绝");
assert(cleanAlias("名".repeat(40)).ok, "正好 40 字可以");
assert(cleanAlias(" fifty shades of grey, a long name here ").ok, "40 内可接受");

console.log("appDisplay: 全部自测通过（" + checks + " 项断言）");
