// 天气：open-meteo（免 key，不需要注册），坐标来自 lib/place.ts。
//
// 三个约束：
// 1. 首屏不能等网络——先读上次缓存立刻画出来，再在后台换新；
// 2. 断网不该让卡片变空——缓存过期也照用，只是标一下「几小时前」；
// 3. 换了城市不能还显示上一个城市的温度——缓存里带着坐标，对不上就重取。
import { invoke } from "./ipc";

export interface Weather {
  /** 采样时间（毫秒）。 */
  at: number;
  temp: number;
  feels: number;
  hum: number;
  /** WMO 天气代码。 */
  code: number;
  hi: number;
  lo: number;
  /** 今天每小时的温度（24 个），画一条趋势线用。取不到就是空数组。 */
  hours: number[];
  /** 这份数据是哪儿的。换城市之后靠它判断缓存还能不能用。 */
  lat: number;
  lon: number;
  name: string;
  /** 那个地方相对 UTC 的偏移（秒）。日出日落要用它算「当地几点」——
   *  机器在 A 地、看的是 B 地天气时，用本机时区算出来的日出会是错的。 */
  tz_offset: number;
}

const KEY = "weather.v1";
/** 半小时一次：天气没必要更勤，open-meteo 的免费额度也不是无限的。 */
const TTL = 30 * 60 * 1000;

interface Raw {
  utc_offset_seconds?: number;
  current?: { temperature_2m?: number; apparent_temperature?: number; relative_humidity_2m?: number; weather_code?: number };
  daily?: { temperature_2m_max?: number[]; temperature_2m_min?: number[] };
  hourly?: { temperature_2m?: number[] };
}

/** 缓存读盘。坏数据当没有。 */
export async function cached(): Promise<Weather | null> {
  try {
    const raw = await invoke<string | null>("setting_get", { key: KEY });
    if (!raw) return null;
    const w = JSON.parse(raw) as Weather;
    if (typeof w.at !== "number" || typeof w.temp !== "number") return null;
    if (!Array.isArray(w.hours)) w.hours = [];
    return w;
  } catch {
    return null;
  }
}

export function stale(w: Weather): boolean {
  return Date.now() - w.at > TTL;
}

/** 这份缓存是不是「这个地方」的。0.05° ≈ 5 公里，够区分城市，又不至于因为
 *  定位抖了几米就重取一次。 */
export function samePlace(w: Weather | null, lat: number, lon: number): boolean {
  if (!w) return false;
  return Math.abs(w.lat - lat) < 0.05 && Math.abs(w.lon - lon) < 0.05;
}

/** 拉一次新的并落库。失败抛错，由调用方决定要不要保留旧值。 */
export async function fetchWeather(place: { lat: number; lon: number; tz: string; name: string }): Promise<Weather> {
  // timezone=auto：open-meteo 按坐标自己算时区，比传 IANA 名字少一个出错的地方
  // （坐标在时区边界上、或者名字拼错，都会让 hourly 的时段对不上本地钟）。
  const url =
    "https://api.open-meteo.com/v1/forecast?latitude=" + place.lat +
    "&longitude=" + place.lon +
    "&current=temperature_2m,apparent_temperature,relative_humidity_2m,weather_code" +
    "&hourly=temperature_2m" +
    "&daily=temperature_2m_max,temperature_2m_min" +
    "&timezone=auto&forecast_days=1";
  const res = await fetch(url, { cache: "no-store" });
  if (!res.ok) throw new Error("天气接口返回 " + res.status);
  const j = (await res.json()) as Raw;
  const c = j.current ?? {};
  if (typeof c.temperature_2m !== "number") throw new Error("天气数据不完整");
  const w: Weather = {
    at: Date.now(),
    temp: Math.round(c.temperature_2m),
    feels: Math.round(c.apparent_temperature ?? c.temperature_2m),
    hum: Math.round(c.relative_humidity_2m ?? 0),
    code: Math.round(c.weather_code ?? 0),
    hi: Math.round(j.daily?.temperature_2m_max?.[0] ?? c.temperature_2m),
    lo: Math.round(j.daily?.temperature_2m_min?.[0] ?? c.temperature_2m),
    // 保留一位小数：全取整会让一条 8~9° 的曲线变成锯齿（那只是舍入，不是天气）。
    hours: (j.hourly?.temperature_2m ?? []).slice(0, 24).map((n) => Math.round(n * 10) / 10),
    lat: place.lat,
    lon: place.lon,
    name: place.name,
    tz_offset: Number(j.utc_offset_seconds ?? -new Date().getTimezoneOffset() * 60),
  };
  invoke("setting_set", { key: KEY, value: JSON.stringify(w) }).catch(() => {});
  return w;
}

export type Sky = "sun" | "partly" | "cloud" | "fog" | "drizzle" | "rain" | "snow" | "storm";

export function sky(code: number): Sky {
  if (code === 0) return "sun";
  if (code === 1 || code === 2) return "partly";
  if (code === 3 || code === 45 || code === 48) return code === 45 || code === 48 ? "fog" : "cloud";
  if (code >= 51 && code <= 57) return "drizzle";
  if ((code >= 61 && code <= 67) || (code >= 80 && code <= 82)) return "rain";
  if ((code >= 71 && code <= 77) || code === 85 || code === 86) return "snow";
  if (code >= 95) return "storm";
  return "cloud";
}

export function label(code: number): string {
  const k = sky(code);
  if (k === "sun") return "晴";
  if (k === "partly") return "多云";
  if (k === "cloud") return code === 3 ? "阴" : "雾";
  if (k === "fog") return "雾";
  if (k === "drizzle") return "毛毛雨";
  if (k === "rain") return code >= 80 ? "阵雨" : code >= 63 ? "中到大雨" : "小雨";
  if (k === "snow") return "雪";
  return "雷阵雨";
}

/** 「3 小时前」——天气不需要精确到分钟，说个大概反而更好读。 */
export function ago(at: number): string {
  const m = Math.floor((Date.now() - at) / 60000);
  if (m < 2) return "刚刚";
  if (m < 60) return m + " 分钟前";
  const h = Math.floor(m / 60);
  if (h < 24) return h + " 小时前";
  return Math.floor(h / 24) + " 天前";
}
