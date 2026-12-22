// 天气在哪儿（DESIGN §6 天气分段）。
//
// 三级降级，先准后稳：
//   1. 你自己设的地点（手动优先——「我常年在这」比每次猜更可信）；
//   2. 系统定位（WebView2 的 geolocation，精确到街，但要 Windows 定位服务开着）；
//   3. IP 定位（一次 HTTP 请求，代理/VPN 下会指到出口节点，所以排第 3）；
//   4. 都拿不到就退回上海，并且**不假装知道**——卡片上不显示「自动定位」。
//
// 缓存 12 小时：地点不像天气，人不会半小时换一个城市。跳过一次网络请求，
// 也避免每次开窗都去骚扰那两个免费接口。
import { invoke } from "./ipc";

export interface Place {
  name: string;
  lat: number;
  lon: number;
  /** IANA 时区，交给 open-meteo 自己换算；拿不到就用本机时区。 */
  tz: string;
  src: "manual" | "gps" | "ip" | "default";
  at: number;
}

const KEY = "weather.place.v1";
const TTL = 12 * 3600_000;

/** 兜底：上海。src='default' 是给界面看的——它决定地点名后面加不加「定位」两个字。 */
export const FALLBACK: Place = {
  name: "上海",
  lat: 31.23,
  lon: 121.47,
  tz: "Asia/Shanghai",
  src: "default",
  at: 0,
};

export async function saved(): Promise<Place | null> {
  try {
    const raw = await invoke<string | null>("setting_get", { key: KEY });
    if (!raw) return null;
    const p = JSON.parse(raw) as Place;
    if (typeof p.lat !== "number" || typeof p.lon !== "number") return null;
    if (typeof p.name !== "string" || !p.name) return null;
    return p;
  } catch {
    return null;
  }
}

export function fresh(p: Place | null): boolean {
  return !!p && Date.now() - p.at < TTL;
}

/** 手动指定就用它，牢牢记住（不带过期时间：人设过的东西不该自己忘）。 */
export async function setManual(name: string, lat: number, lon: number, tz: string): Promise<Place> {
  const p: Place = { name, lat, lon, tz, src: "manual", at: Date.now() };
  try {
    await invoke("setting_set", { key: KEY, value: JSON.stringify(p) });
  } catch {
    /* 写不进去也先用着：这一次的界面是对的 */
  }
  return p;
}

export async function forget(): Promise<void> {
  try {
    await invoke("setting_set", { key: KEY, value: "" });
  } catch {
    /* 同上 */
  }
}

/** 系统定位。
 *
 *  走 Rust 侧的 WinRT Geolocator，不走 navigator.geolocation：后者在这台机器上
 *  永远超时（既没弹授权也不报拒绝），只能看到一个 timeout，分不清是「没开定位服务」
 *  还是「接口坏了」。Rust 那条路能拿到真实错误码，超时也有硬上限。
 *  Rust 拿不到才退回浏览器那条——别的机器上它可能是好的。 */
async function gps(timeout = 5000): Promise<{ lat: number; lon: number }> {
  try {
    const g = await invoke<{ lat: number; lon: number; accuracy: number }>("geo_locate", { timeout_ms: timeout });
    return { lat: g.lat, lon: g.lon };
  } catch {
    /* 走浏览器那条 */
  }
  return new Promise((ok, no) => {
    if (typeof navigator === "undefined" || !navigator.geolocation) {
      no(new Error("环境不支持定位"));
      return;
    }
    navigator.geolocation.getCurrentPosition(
      (pos) => ok({ lat: pos.coords.latitude, lon: pos.coords.longitude }),
      (e) => no(new Error(e.message || "定位失败")),
      { timeout: 4000, maximumAge: 600_000, enableHighAccuracy: false },
    );
  });
}

/** 坐标反查城市名。bigdatacloud 免 key、支持中文，比再猜一遍好。 */
async function cityOf(lat: number, lon: number): Promise<{ name: string; tz: string }> {
  try {
    const u =
      "https://api.bigdatacloud.net/data/reverse-geocode-client?latitude=" +
      lat + "&longitude=" + lon + "&localityLanguage=zh";
    const res = await fetch(u, { cache: "no-store" });
    if (!res.ok) throw new Error(String(res.status));
    const j: any = await res.json();
    const name =
      j.city || j.locality || j.principalSubdivision || j.countryName || "";
    return { name: String(name).replace(/(市|省|自治区)$/, "") || "当前位置", tz: "auto" };
  } catch {
    return { name: "当前位置", tz: "auto" };
  }
}

/** IP 定位。ip-api 免费版只给 http，中文；不通再试 ipinfo（https，英文）。
 *  两个都是「大概在哪」——挂着代理时它会指到出口节点，这就是它排 gps 后面的原因。 */
async function byIp(): Promise<Place> {
  try {
    const res = await fetch(
      "http://ip-api.com/json/?fields=status,city,regionName,country,lat,lon,timezone&lang=zh-CN",
      { cache: "no-store" },
    );
    const j: any = await res.json();
    if (j.status === "success" && typeof j.lat === "number") {
      return {
        name: String(j.city || j.regionName || j.country || "未知位置"),
        lat: j.lat,
        lon: j.lon,
        tz: String(j.timezone || "auto"),
        src: "ip",
        at: Date.now(),
      };
    }
  } catch {
    /* 走下一个 */
  }
  const res = await fetch("https://ipinfo.io/json", { cache: "no-store" });
  if (!res.ok) throw new Error("IP 定位失败");
  const j: any = await res.json();
  const loc = String(j.loc || "").split(",");
  const lat = Number(loc[0]);
  const lon = Number(loc[1]);
  if (!Number.isFinite(lat) || !Number.isFinite(lon)) throw new Error("IP 定位没给出坐标");
  return {
    name: String(j.city || j.region || j.country || "未知位置"),
    lat,
    lon,
    tz: String(j.timezone || "auto"),
    src: "ip",
    at: Date.now(),
  };
}

/** 某个 IANA 时区此刻的偏移（分钟）。Intl 在 WebView2 里可用。 */
function tzOffset(tz: string): number | null {
  try {
    const d = new Date();
    const parts = new Intl.DateTimeFormat("en-US", {
      timeZone: tz,
      hour12: false,
      year: "numeric",
      month: "2-digit",
      day: "2-digit",
      hour: "2-digit",
      minute: "2-digit",
      second: "2-digit",
    }).formatToParts(d);
    const at = (k: string) => Number(parts.find((x) => x.type === k)?.value ?? 0);
    const asUtc = Date.UTC(at("year"), at("month") - 1, at("day"), at("hour") % 24, at("minute"), at("second"));
    return Math.round((asUtc - d.getTime()) / 60000);
  } catch {
    return null;
  }
}

/** 探一次。返回的 src 告诉调用方这次是靠什么定到的——界面上「上海」和「上海 · 定位」
 *  是两句话，不该混着说。 */
export async function detect(): Promise<Place> {
  try {
    const g = await gps();
    const c = await cityOf(g.lat, g.lon);
    const p: Place = { name: c.name, lat: g.lat, lon: g.lon, tz: c.tz, src: "gps", at: Date.now() };
    await invoke("setting_set", { key: KEY, value: JSON.stringify(p) }).catch(() => {});
    return p;
  } catch {
    /* 定位没开或不给权限都是正常的，降级到 IP */
  }
  const p = await byIp();
  // 挂了代理/VPN 时 IP 会指到出口节点。判据不是「城市名看着像不像」，
  // 而是**时区对不上**：人在上海、机器时钟东八区，出口在法兰克福（UTC+1），
  // 差 7 小时——这种「地点」拿到的天气和日照都是别人的。
  // 差 3 小时以上就不信它，宁愿退回兜底值，也不把人送到一个他没去过的地方。
  if (p.tz && p.tz !== "auto") {
    const there = tzOffset(p.tz);
    const here = -new Date().getTimezoneOffset();
    if (there !== null && Math.abs(there - here) >= 180) {
      throw new Error("IP 定的时区和本机差太多，可能是代理");
    }
  }
  await invoke("setting_set", { key: KEY, value: JSON.stringify(p) }).catch(() => {});
  return p;
}

/** 启动时用哪一个：缓存够新就用缓存（哪怕它是上次 IP 猜的），否则重探。
 *  探不到就 FALLBACK——天气卡宁可显示上海的温度，也不能空着。 */
export async function current(): Promise<Place> {
  const c = await saved();
  // 手动设的永不过期；自动探的 12 小时后重来。
  if (c && (c.src === "manual" || fresh(c))) return c;
  try {
    return await detect();
  } catch {
    return c ?? FALLBACK;
  }
}
