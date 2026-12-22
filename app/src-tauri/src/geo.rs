//! 定位（DESIGN §6 天气分段）。
//!
//! 为什么不用 WebView2 的 navigator.geolocation：实测在这台机器上它一直超时
//! （4 秒等不到回调，既没弹授权也没报拒绝）。WinRT 的 Geolocator 读的是同一份
//! 系统定位服务，但它有明确的返回值和错误码——能区分「没开定位服务」和「超时」，
//! 前端那层就只能看到一个 timeout。
//!
//! 只做一件事：问一次「我在哪」，超时就认输。不做监听、不轮询——
//! 桌面机器不会移动，半小时一次都嫌多。

#[derive(Debug, Clone, serde::Serialize)]
pub struct Geo {
    pub lat: f64,
    pub lon: f64,
    /// 精度（米）。大于 5000 说明是基站/IP 级定位，拿来定城市够用，报街道就不诚实。
    pub accuracy: f64,
}

#[cfg(windows)]
mod imp {
    use super::Geo;
    use std::sync::mpsc;
    use std::time::Duration;
    use windows::Devices::Geolocation::{Geolocator, PositionAccuracy};
    use windows::Foundation::IAsyncOperation;
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

    /// 问一次位置。`timeout_ms` 是硬上限：调用方在 UI 线程上等它，不能无限等。
    pub fn locate(timeout_ms: u64) -> Result<Geo, String> {
        let (tx, rx) = mpsc::channel::<Result<Geo, String>>();
        std::thread::spawn(move || {
            let _ = tx.send(ask());
        });
        match rx.recv_timeout(Duration::from_millis(timeout_ms)) {
            Ok(r) => r,
            // 线程还在跑也认输：这个值不值得让人多等一秒。
            Err(_) => Err("定位超时".into()),
        }
    }

    fn ask() -> Result<Geo, String> {
        // WinRT 对象要求线程初始化过 COM。MTA 更快（不用泵消息），
        // 而这个线程只做一次同步等待，没有 UI。
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        // S_FALSE（已初始化过）也是成功，只有失败码才算错。
        if hr.is_err() && hr.0 != 1 {
            return Err(format!("COM 初始化失败：{hr:?}"));
        }
        let out = ask_inner();
        unsafe { CoUninitialize() };
        out
    }

    fn ask_inner() -> Result<Geo, String> {
        let loc = Geolocator::new().map_err(|e| format!("拿不到定位器：{e}"))?;
        // Default = 城市级精度：走 WiFi/基站就够，不必为背景温度点一次 GPS（费电、还慢）。
        let _ = loc.SetDesiredAccuracy(PositionAccuracy::Default);
        // 10 分钟内的旧位置也接受：桌面机器挪不动，省掉一次冷启动定位。
        let op: IAsyncOperation<_> = loc
            .GetGeopositionAsyncWithAgeAndTimeout(
                windows::Foundation::TimeSpan { Duration: 600 * 10_000_000 },
                windows::Foundation::TimeSpan { Duration: 8 * 10_000_000 },
            )
            .map_err(|e| format!("发起定位失败：{e}"))?;
        let pos = op.get().map_err(|e| format!("定位没有结果：{e}"))?;
        let c = pos.Coordinate().map_err(|e| format!("没有坐标：{e}"))?;
        let p = c.Point().and_then(|p| p.Position()).map_err(|e| format!("坐标读不出来：{e}"))?;
        let accuracy = c.Accuracy().unwrap_or(0.0);
        if p.Latitude == 0.0 && p.Longitude == 0.0 {
            // (0,0) 是几内亚湾，不是你在的地方——系统没拿到位置时会这么给。
            return Err("系统还没定到位".into());
        }
        Ok(Geo { lat: p.Latitude, lon: p.Longitude, accuracy })
    }
}

#[cfg(not(windows))]
mod imp {
    use super::Geo;
    /// macOS / Linux 没有免权限的系统定位接口（CoreLocation 要授权弹窗、geoip 服务不一定装），
    /// 退一步用出口 IP 的城市级定位：精度写 5000，前端据此知道只能拿来定城市。
    pub fn locate(timeout_ms: u64) -> Result<Geo, String> {
        let agent = ureq::AgentBuilder::new()
            .timeout(std::time::Duration::from_millis(timeout_ms.max(800)))
            .build();
        let resp = agent
            .get("http://ip-api.com/json/?fields=status,lat,lon,message")
            .call()
            .map_err(|e| format!("定位失败：{e}"))?;
        let v: serde_json::Value = resp.into_json().map_err(|e| format!("定位结果读不出来：{e}"))?;
        if v.get("status").and_then(|s| s.as_str()) != Some("success") {
            return Err("系统还没定到位".into());
        }
        let lat = v.get("lat").and_then(|x| x.as_f64()).ok_or_else(|| "定位没有结果：缺纬度".to_string())?;
        let lon = v.get("lon").and_then(|x| x.as_f64()).ok_or_else(|| "定位没有结果：缺经度".to_string())?;
        Ok(Geo { lat, lon, accuracy: 5000.0 })
    }
}

/// 问一次位置，最多等 `timeout_ms` 毫秒。
pub fn locate(timeout_ms: u64) -> Result<Geo, String> {
    imp::locate(timeout_ms)
}
