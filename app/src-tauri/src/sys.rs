//! 系统读数：CPU / 内存。
//!
//! 为什么单独一个模块而不是塞进 commands.rs：sysinfo 的 CPU 使用率是「两次采样之差」，
//! 必须留一个常驻的 System 实例，否则每次调用都是 0（刚建的实例没有上一帧）。
//! 这也是为什么它在 lib.rs 里被 manage 成一个 State。

use std::sync::Mutex;

use serde::Serialize;
use sysinfo::System;

pub struct Sys {
    inner: Mutex<System>,
}

#[derive(Debug, Serialize)]
pub struct SysUsage {
    /// 全局 CPU 占用百分比（0–100）。
    pub cpu: f32,
    /// 已用内存 / 总内存，字节。
    pub mem_used: u64,
    pub mem_total: u64,
    /// 已用内存百分比（0–100），前端直接画进度条。
    pub mem_pct: f32,
    /// 开机时长（秒）。第一屏左下角偶尔用得上，顺手带上。
    pub uptime: u64,
}

impl Sys {
    pub fn new() -> Self {
        let mut s = System::new();
        // 先采一次基线；下一次 refresh 才有差值可用。
        s.refresh_cpu_usage();
        s.refresh_memory();
        Self { inner: Mutex::new(s) }
    }

    pub fn read(&self) -> Result<SysUsage, String> {
        let mut s = self.inner.lock().map_err(|_| "系统读数锁被污染".to_string())?;
        s.refresh_cpu_usage();
        s.refresh_memory();
        let total = s.total_memory();
        let used = s.used_memory();
        Ok(SysUsage {
            cpu: s.global_cpu_usage(),
            mem_used: used,
            mem_total: total,
            mem_pct: if total > 0 { (used as f64 / total as f64 * 100.0) as f32 } else { 0.0 },
            uptime: System::uptime(),
        })
    }
}

impl Default for Sys {
    fn default() -> Self {
        Self::new()
    }
}
