//! Read-only Linux system resource parsing and sampling.

use std::ffi::CString;
use std::fs;
use std::future::Future;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use moto_dev_center_core::{
    CollectionEnvironment, CpuMetrics, DiskUsage, LoadAverages, MemoryUsage, MetricStatus,
    MetricValue, MountMetrics, SwapUsage, SystemSnapshot,
};

use crate::config::SystemConfig;
use crate::host::{CollectionError, collect_snapshot_from_paths_at, detect_current_environment};

/// Aggregate CPU counters from the first eight `/proc/stat` fields.
///
/// Guest time is deliberately excluded because Linux already includes it in
/// user and nice time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CpuCounters {
    values: [u64; 8],
}

impl CpuCounters {
    fn total(self) -> u64 {
        self.values.iter().sum()
    }

    fn busy(self) -> u64 {
        [0, 1, 2, 5, 6, 7]
            .iter()
            .map(|&index| self.values[index])
            .sum()
    }
}

/// Parse the aggregate `cpu` line from `/proc/stat`.
pub(crate) fn parse_cpu_counters(contents: &str) -> Result<CpuCounters, String> {
    let line = contents
        .lines()
        .find(|line| line.trim_start().starts_with("cpu "))
        .ok_or_else(|| "aggregate CPU counters are missing".to_owned())?;
    let mut fields = line.split_whitespace();
    if fields.next() != Some("cpu") {
        return Err("invalid aggregate CPU counter prefix".to_owned());
    }
    let raw: Vec<&str> = fields.collect();
    if raw.len() < 8 {
        return Err("aggregate CPU counters have fewer than eight fields".to_owned());
    }
    let mut values = [0_u64; 8];
    for (index, slot) in values.iter_mut().enumerate() {
        *slot = raw[index]
            .parse::<u64>()
            .map_err(|_| format!("invalid aggregate CPU counter {:?}", raw[index]))?;
    }
    Ok(CpuCounters { values })
}

/// Calculate overall utilization from two aggregate counter samples.
pub(crate) fn cpu_usage_percent(
    previous: CpuCounters,
    current: CpuCounters,
) -> Result<f64, String> {
    if current
        .values
        .iter()
        .zip(previous.values.iter())
        .any(|(current, previous)| current < previous)
    {
        return Err("CPU counters regressed between samples".to_owned());
    }
    let total_delta = current.total().saturating_sub(previous.total());
    let busy_delta = current.busy().saturating_sub(previous.busy());
    if total_delta == 0 {
        return Err("CPU total counter did not advance".to_owned());
    }
    if busy_delta > total_delta {
        return Err("CPU busy delta exceeds total delta".to_owned());
    }
    let percent = 100.0 * busy_delta as f64 / total_delta as f64;
    if !percent.is_finite() {
        return Err("CPU utilization is not finite".to_owned());
    }
    Ok(percent.clamp(0.0, 100.0))
}

/// Parse CPU model and logical processor count from `/proc/cpuinfo`.
pub(crate) fn parse_cpu_info(contents: &str) -> Result<(Option<String>, u32), String> {
    let mut model = None;
    let mut logical_cores = 0_u32;
    for line in contents.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        if key == "processor" && !value.is_empty() {
            logical_cores = logical_cores
                .checked_add(1)
                .ok_or_else(|| "logical CPU count overflowed".to_owned())?;
        } else if model.is_none()
            && matches!(key, "model name" | "Hardware" | "cpu model")
            && !value.is_empty()
        {
            model = Some(value.to_owned());
        }
    }
    if logical_cores == 0 {
        return Err("logical CPU count is missing".to_owned());
    }
    Ok((model, logical_cores))
}

/// Parse and validate `/proc/loadavg` contents.
pub(crate) fn parse_load_averages(contents: &str) -> Result<LoadAverages, String> {
    let values: Vec<&str> = contents.split_whitespace().collect();
    if values.len() < 3 {
        return Err("load averages are missing".to_owned());
    }
    let mut parsed = [0.0_f64; 3];
    for (index, slot) in parsed.iter_mut().enumerate() {
        *slot = values[index]
            .parse::<f64>()
            .map_err(|_| format!("invalid load average {:?}", values[index]))?;
        if !slot.is_finite() || *slot < 0.0 {
            return Err(format!("invalid load average {:?}", values[index]));
        }
    }
    Ok(LoadAverages {
        one: parsed[0],
        five: parsed[1],
        fifteen: parsed[2],
    })
}

/// Parse `/proc/meminfo` into byte-based physical memory and swap usage.
pub(crate) fn parse_memory(contents: &str) -> Result<(MemoryUsage, SwapUsage), String> {
    let mut total = None;
    let mut available = None;
    let mut swap_total = None;
    let mut swap_free = None;
    for line in contents.lines() {
        let Some((key, raw_value)) = line.split_once(':') else {
            continue;
        };
        let mut fields = raw_value.split_whitespace();
        let Some(raw_number) = fields.next() else {
            continue;
        };
        let kib = raw_number
            .parse::<u64>()
            .map_err(|_| format!("invalid memory counter {key:?}"))?;
        let bytes = kib
            .checked_mul(1024)
            .ok_or_else(|| format!("memory counter {key:?} overflows bytes"))?;
        match key.trim() {
            "MemTotal" => total = Some(bytes),
            "MemAvailable" => available = Some(bytes),
            "SwapTotal" => swap_total = Some(bytes),
            "SwapFree" => swap_free = Some(bytes),
            _ => {}
        }
    }
    let total = total.ok_or_else(|| "MemTotal is missing".to_owned())?;
    let available = available.ok_or_else(|| "MemAvailable is missing".to_owned())?;
    let swap_total = swap_total.ok_or_else(|| "SwapTotal is missing".to_owned())?;
    let swap_free = swap_free.ok_or_else(|| "SwapFree is missing".to_owned())?;
    if total == 0 || available > total {
        return Err("physical memory counters are inconsistent".to_owned());
    }
    if swap_free > swap_total {
        return Err("swap counters are inconsistent".to_owned());
    }
    let used = total - available;
    let swap_used = swap_total - swap_free;
    let used_percent = if swap_total == 0 {
        MetricValue::unavailable(MetricStatus::NotApplicable, "swap is not configured")
    } else {
        MetricValue::available(100.0 * swap_used as f64 / swap_total as f64)
    };
    Ok((
        MemoryUsage {
            total_bytes: total,
            available_bytes: available,
            used_bytes: used,
            used_percent: 100.0 * used as f64 / total as f64,
        },
        SwapUsage {
            total_bytes: swap_total,
            free_bytes: swap_free,
            used_bytes: swap_used,
            used_percent,
        },
    ))
}

/// Collect a system resource snapshot using configured fixed local sources.
pub async fn collect_system(config: &SystemConfig) -> Result<SystemSnapshot, CollectionError> {
    let environment = detect_current_environment();
    collect_system_with(
        config,
        environment,
        |path: &Path| fs::read_to_string(path),
        tokio::time::sleep(config.sample_interval),
        unix_ms_now,
    )
    .await
}

fn unix_ms_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

async fn collect_system_with<Read, Sleep, Now>(
    config: &SystemConfig,
    environment: CollectionEnvironment,
    mut read: Read,
    sleep: Sleep,
    mut now: Now,
) -> Result<SystemSnapshot, CollectionError>
where
    Read: FnMut(&Path) -> io::Result<String>,
    Sleep: Future<Output = ()>,
    Now: FnMut() -> u64,
{
    let sample_started_at_unix_ms = now();
    let first_cpu = read(&config.sources.cpu_stat)
        .map_err(|error| error.to_string())
        .and_then(|contents| parse_cpu_counters(&contents));
    if first_cpu.is_ok() {
        sleep.await;
    }
    let usage_percent = match first_cpu {
        Ok(previous) => read(&config.sources.cpu_stat)
            .map_err(|error| error.to_string())
            .and_then(|contents| parse_cpu_counters(&contents))
            .and_then(|current| cpu_usage_percent(previous, current))
            .map_or_else(
                |error| MetricValue::unavailable(MetricStatus::Unavailable, error),
                MetricValue::available,
            ),
        Err(error) => MetricValue::unavailable(MetricStatus::Unavailable, error),
    };

    let (model, logical_cores) = match read(&config.sources.cpu_info)
        .map_err(|error| error.to_string())
        .and_then(|contents| parse_cpu_info(&contents))
    {
        Ok((model, cores)) => (model, MetricValue::available(cores)),
        Err(error) => (
            None,
            MetricValue::unavailable(MetricStatus::Unavailable, error),
        ),
    };
    let load_averages = read(&config.sources.load_average)
        .map_err(|error| error.to_string())
        .and_then(|contents| parse_load_averages(&contents))
        .map_or_else(
            |error| MetricValue::unavailable(MetricStatus::Unavailable, error),
            MetricValue::available,
        );
    let (memory, swap) = match read(&config.sources.memory)
        .map_err(|error| error.to_string())
        .and_then(|contents| parse_memory(&contents))
    {
        Ok((memory, swap)) => (MetricValue::available(memory), MetricValue::available(swap)),
        Err(error) => (
            MetricValue::unavailable(MetricStatus::Unavailable, error.clone()),
            MetricValue::unavailable(MetricStatus::Unavailable, error),
        ),
    };
    let temperature_celsius = collect_temperature(&config.sources.thermal_root, &mut read);
    let mounts = config
        .mounts
        .iter()
        .map(|path| MountMetrics {
            path: path.display().to_string(),
            usage: disk_usage(path).map_or_else(
                |error| MetricValue::unavailable(MetricStatus::Unavailable, error),
                MetricValue::available,
            ),
        })
        .collect();
    let sample_completed_at_unix_ms = now();
    let host = collect_snapshot_from_paths_at(
        &config.sources.hostname,
        &config.sources.os_release,
        &config.sources.uptime,
        environment,
        now(),
    )?;

    Ok(SystemSnapshot {
        host,
        sample_started_at_unix_ms,
        sample_completed_at_unix_ms,
        cpu: CpuMetrics {
            model,
            logical_cores,
            usage_percent,
            load_averages,
        },
        memory,
        swap,
        temperature_celsius,
        mounts,
        truncated: false,
    })
}

fn disk_usage(path: &Path) -> Result<DiskUsage, String> {
    let path_string = CString::new(path.as_os_str().as_bytes())
        .map_err(|_| "mount path contains a NUL byte".to_owned())?;
    // SAFETY: `path_string` is NUL-terminated and `stats` points to valid
    // writable storage for the duration of this call.
    let stats = unsafe {
        let mut stats = std::mem::zeroed::<libc::statvfs>();
        if libc::statvfs(path_string.as_ptr(), &mut stats) != 0 {
            return Err(format!(
                "failed to read disk capacity for {}: {}",
                path.display(),
                io::Error::last_os_error()
            ));
        }
        stats
    };
    let unit = if stats.f_frsize == 0 {
        stats.f_bsize
    } else {
        stats.f_frsize
    };
    let total_bytes = stats
        .f_blocks
        .checked_mul(unit)
        .ok_or_else(|| "disk total overflows bytes".to_owned())?;
    let available_bytes = stats
        .f_bavail
        .checked_mul(unit)
        .ok_or_else(|| "disk available bytes overflow".to_owned())?;
    if total_bytes == 0 || available_bytes > total_bytes {
        return Err("disk counters are inconsistent".to_owned());
    }
    let used_bytes = total_bytes - available_bytes;
    Ok(DiskUsage {
        total_bytes,
        available_bytes,
        used_bytes,
        used_percent: 100.0 * used_bytes as f64 / total_bytes as f64,
    })
}

fn collect_temperature<Read>(root: &Path, read: &mut Read) -> MetricValue<f64>
where
    Read: FnMut(&Path) -> io::Result<String>,
{
    let entries = match fs::read_dir(root) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return MetricValue::unavailable(
                MetricStatus::Unsupported,
                "CPU thermal sensors are not exposed",
            );
        }
        Err(error) => {
            return MetricValue::unavailable(
                MetricStatus::Unavailable,
                format!("failed to inspect CPU thermal sensors: {error}"),
            );
        }
    };

    let mut candidates = Vec::new();
    for (index, entry) in entries.enumerate() {
        if index >= 64 {
            break;
        }
        let Ok(entry) = entry else { continue };
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.starts_with("thermal_zone") {
            continue;
        }
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if !file_type.is_dir() || file_type.is_symlink() {
            continue;
        }
        let type_path = entry.path().join("type");
        let Ok(sensor_type) = read(&type_path) else {
            continue;
        };
        let sensor_type = sensor_type.trim();
        let Some(priority) = ["x86_pkg_temp", "k10temp", "coretemp", "cpu_thermal"]
            .iter()
            .position(|candidate| *candidate == sensor_type)
        else {
            continue;
        };
        candidates.push((priority, name, entry.path().join("temp")));
    }
    candidates.sort_by(|left, right| (&left.0, &left.1).cmp(&(&right.0, &right.1)));
    if candidates.is_empty() {
        return MetricValue::unavailable(
            MetricStatus::Unsupported,
            "no supported CPU temperature sensor was found",
        );
    }

    let mut last_error = None;
    for (_, _, path) in candidates {
        match read(&path) {
            Ok(contents) => match parse_temperature(&contents) {
                Ok(value) => return MetricValue::available(value),
                Err(error) => last_error = Some(error),
            },
            Err(error) => last_error = Some(format!("failed to read CPU temperature: {error}")),
        }
    }
    MetricValue::unavailable(
        MetricStatus::Unavailable,
        last_error.unwrap_or_else(|| "CPU temperature is unavailable".to_owned()),
    )
}

fn parse_temperature(contents: &str) -> Result<f64, String> {
    let milli_degrees = contents
        .trim()
        .parse::<i64>()
        .map_err(|_| "invalid CPU temperature reading".to_owned())?;
    let celsius = milli_degrees as f64 / 1000.0;
    if !celsius.is_finite() || !(-50.0..=200.0).contains(&celsius) {
        return Err("CPU temperature reading is outside the supported range".to_owned());
    }
    Ok(celsius)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn calculates_cpu_usage_from_counter_deltas() {
        let previous =
            parse_cpu_counters("cpu 100 0 100 700 0 0 0 0 0 0\ncpu0 1 2 3 4 5 6 7 8\n").unwrap();
        let current = parse_cpu_counters("cpu 150 0 150 1000 0 0 0 0 100 100\n").unwrap();
        // Guest fields are excluded: busy delta 100 out of total delta 400.
        assert_eq!(cpu_usage_percent(previous, current).unwrap(), 25.0);
    }

    #[test]
    fn rejects_invalid_cpu_counter_sequences() {
        let previous = parse_cpu_counters("cpu 100 0 100 700 0 0 0 0\n").unwrap();
        let same = parse_cpu_counters("cpu 100 0 100 700 0 0 0 0\n").unwrap();
        let regressed = parse_cpu_counters("cpu 99 0 100 700 0 0 0 0\n").unwrap();
        assert!(cpu_usage_percent(previous, same).is_err());
        assert!(cpu_usage_percent(previous, regressed).is_err());
        assert!(parse_cpu_counters("cpu0 1 2 3 4 5 6 7 8\n").is_err());
        assert!(parse_cpu_counters("cpu 1 2 nope 4 5 6 7 8\n").is_err());
        assert!(parse_cpu_counters("cpu 1 2 3\n").is_err());
    }

    #[test]
    fn parses_cpu_identity_and_load() {
        let (model, cores) =
            parse_cpu_info("processor: 0\nmodel name: Example CPU\nprocessor: 1\nprocessor: 2\n")
                .unwrap();
        assert_eq!(model.as_deref(), Some("Example CPU"));
        assert_eq!(cores, 3);
        assert!(parse_cpu_info("model name: No processors\n").is_err());
        let load = parse_load_averages("0.25 1.5 2.75 1/100 123\n").unwrap();
        assert_eq!(load.one, 0.25);
        assert_eq!(load.five, 1.5);
        assert_eq!(load.fifteen, 2.75);
        for invalid in ["", "1 2", "NaN 1 2", "-1 1 2", "one 1 2"] {
            assert!(parse_load_averages(invalid).is_err());
        }
    }

    #[test]
    fn parses_memory_and_zero_swap_without_fake_percentage() {
        let (memory, swap) = parse_memory(
            "MemTotal: 1000 kB\nMemAvailable: 250 kB\nSwapTotal: 0 kB\nSwapFree: 0 kB\n",
        )
        .unwrap();
        assert_eq!(memory.total_bytes, 1_024_000);
        assert_eq!(memory.available_bytes, 256_000);
        assert_eq!(memory.used_bytes, 768_000);
        assert_eq!(memory.used_percent, 75.0);
        assert_eq!(swap.total_bytes, 0);
        assert_eq!(swap.used_bytes, 0);
        assert_eq!(swap.used_percent.status, MetricStatus::NotApplicable);
        assert_eq!(swap.used_percent.value, None);

        let (_, swap) = parse_memory(
            "MemTotal: 1000 kB\nMemAvailable: 500 kB\nSwapTotal: 200 kB\nSwapFree: 50 kB\n",
        )
        .unwrap();
        assert_eq!(swap.used_bytes, 153_600);
        assert_eq!(swap.used_percent.value, Some(75.0));
    }

    struct SystemFixture {
        root: PathBuf,
    }

    impl SystemFixture {
        fn new(label: &str) -> Self {
            static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let id = NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let root = std::env::temp_dir()
                .join(format!("moto-system-{label}-{}-{id}", std::process::id()));
            fs::create_dir_all(root.join("thermal_zone0")).unwrap();
            fs::write(
                root.join("cpuinfo"),
                "processor: 0\nmodel name: Fixture CPU\nprocessor: 1\n",
            )
            .unwrap();
            fs::write(root.join("loadavg"), "0.25 0.5 0.75 1/100 1\n").unwrap();
            fs::write(
                root.join("meminfo"),
                "MemTotal: 1000 kB\nMemAvailable: 250 kB\nSwapTotal: 0 kB\nSwapFree: 0 kB\n",
            )
            .unwrap();
            fs::write(root.join("hostname"), "fixture-host\n").unwrap();
            fs::write(root.join("os-release"), "NAME=FixtureOS\nVERSION_ID=1\n").unwrap();
            fs::write(root.join("uptime"), "42.5 0.0\n").unwrap();
            fs::write(root.join("thermal_zone0/type"), "x86_pkg_temp\n").unwrap();
            fs::write(root.join("thermal_zone0/temp"), "45500\n").unwrap();
            Self { root }
        }

        fn config(&self) -> SystemConfig {
            SystemConfig {
                mounts: vec![self.root.clone(), self.root.join("missing-mount")],
                sample_interval: std::time::Duration::from_millis(1),
                sources: crate::config::SystemSourcePaths {
                    cpu_stat: self.root.join("stat"),
                    cpu_info: self.root.join("cpuinfo"),
                    load_average: self.root.join("loadavg"),
                    memory: self.root.join("meminfo"),
                    thermal_root: self.root.clone(),
                    hostname: self.root.join("hostname"),
                    os_release: self.root.join("os-release"),
                    uptime: self.root.join("uptime"),
                },
            }
        }
    }

    impl Drop for SystemFixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    fn counter_reader<'a>(
        fixture: &'a SystemFixture,
        reads: &'a mut usize,
    ) -> impl FnMut(&Path) -> io::Result<String> + 'a {
        move |path| {
            if path == fixture.root.join("stat") {
                *reads += 1;
                return Ok(if *reads == 1 {
                    "cpu 100 0 100 700 0 0 0 0\n".to_owned()
                } else {
                    "cpu 150 0 150 1000 0 0 0 0\n".to_owned()
                });
            }
            fs::read_to_string(path)
        }
    }

    #[tokio::test]
    async fn collects_timed_system_snapshot_with_partial_mount_failure() {
        let fixture = SystemFixture::new("success");
        let mut reads = 0;
        let reader = counter_reader(&fixture, &mut reads);
        let times = [1_000_u64, 1_100, 1_100];
        let mut time_index = 0;
        let snapshot = collect_system_with(
            &fixture.config(),
            CollectionEnvironment::Container,
            reader,
            std::future::ready(()),
            || {
                let value = times[time_index.min(times.len() - 1)];
                time_index += 1;
                value
            },
        )
        .await
        .unwrap();
        assert_eq!(snapshot.host.environment, CollectionEnvironment::Container);
        assert_eq!(snapshot.host.hostname, "fixture-host");
        assert_eq!(snapshot.host.collected_at_unix_ms, 1_100);
        assert_eq!(snapshot.sample_started_at_unix_ms, 1_000);
        assert_eq!(snapshot.sample_completed_at_unix_ms, 1_100);
        assert_eq!(snapshot.cpu.model.as_deref(), Some("Fixture CPU"));
        assert_eq!(snapshot.cpu.logical_cores.value, Some(2));
        assert_eq!(snapshot.cpu.usage_percent.value, Some(25.0));
        assert_eq!(snapshot.memory.value.unwrap().used_percent, 75.0);
        assert_eq!(snapshot.temperature_celsius.value, Some(45.5));
        assert_eq!(snapshot.mounts.len(), 2);
        assert_eq!(snapshot.mounts[0].usage.status, MetricStatus::Available);
        assert_eq!(snapshot.mounts[1].usage.status, MetricStatus::Unavailable);
        assert!(snapshot.mounts[0].usage.value.unwrap().total_bytes > 0);
    }

    #[tokio::test]
    async fn preserves_valid_metrics_when_other_sources_fail() {
        let fixture = SystemFixture::new("partial");
        fs::write(fixture.root.join("meminfo"), "MemTotal: nope\n").unwrap();
        fs::write(fixture.root.join("thermal_zone0/type"), "gpu\n").unwrap();
        fs::write(fixture.root.join("stat"), "cpu invalid\n").unwrap();
        let snapshot = collect_system_with(
            &fixture.config(),
            CollectionEnvironment::Host,
            |path: &Path| fs::read_to_string(path),
            std::future::ready(()),
            || 1_000,
        )
        .await
        .unwrap();
        assert_eq!(snapshot.cpu.usage_percent.status, MetricStatus::Unavailable);
        assert_eq!(snapshot.memory.status, MetricStatus::Unavailable);
        assert_eq!(snapshot.swap.status, MetricStatus::Unavailable);
        assert_eq!(
            snapshot.temperature_celsius.status,
            MetricStatus::Unsupported
        );
        assert_eq!(snapshot.cpu.logical_cores.value, Some(2));
        assert_eq!(snapshot.mounts[0].usage.status, MetricStatus::Available);
    }

    #[tokio::test]
    async fn rejects_implausible_temperature_and_missing_host_identity() {
        let fixture = SystemFixture::new("identity");
        fs::write(fixture.root.join("thermal_zone0/temp"), "999999\n").unwrap();
        let snapshot = collect_system_with(
            &fixture.config(),
            CollectionEnvironment::Host,
            |path: &Path| fs::read_to_string(path),
            std::future::ready(()),
            || 1_000,
        )
        .await
        .unwrap();
        assert_eq!(
            snapshot.temperature_celsius.status,
            MetricStatus::Unavailable
        );
        assert_eq!(snapshot.temperature_celsius.value, None);

        fs::remove_file(fixture.root.join("hostname")).unwrap();
        let error = collect_system_with(
            &fixture.config(),
            CollectionEnvironment::Host,
            |path: &Path| fs::read_to_string(path),
            std::future::ready(()),
            || 1_000,
        )
        .await
        .expect_err("missing required hostname fails collection");
        assert!(error.to_string().contains("hostname"));
    }

    #[test]
    fn rejects_missing_inconsistent_and_overflowing_memory() {
        for invalid in [
            "MemAvailable: 1 kB\nSwapTotal: 0 kB\nSwapFree: 0 kB\n",
            "MemTotal: 100 kB\nMemAvailable: 200 kB\nSwapTotal: 0 kB\nSwapFree: 0 kB\n",
            "MemTotal: 100 kB\nMemAvailable: 20 kB\nSwapTotal: 10 kB\nSwapFree: 20 kB\n",
            "MemTotal: 0 kB\nMemAvailable: 0 kB\nSwapTotal: 0 kB\nSwapFree: 0 kB\n",
            "MemTotal: 18014398509481984 kB\nMemAvailable: 1 kB\nSwapTotal: 0 kB\nSwapFree: 0 kB\n",
        ] {
            assert!(parse_memory(invalid).is_err());
        }
    }
}
