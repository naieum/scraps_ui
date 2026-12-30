//! Bounded in-process cache plus optional driver data for devices that support it.
use super::*;
use anyhow::{Context, Result, ensure};
use std::{
    collections::{HashMap, VecDeque},
    path::Path,
};
use wgpu as w;

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PipelineStats {
    pub hits: u64,
    pub misses: u64,
    pub failures: u64,
    pub evictions: u64,
    pub entries: usize,
}
type Cached = std::result::Result<w::RenderPipeline, String>;
#[derive(Default)]
pub(super) struct PipelineCache {
    entries: HashMap<u64, Cached>,
    order: VecDeque<u64>,
    stats: PipelineStats,
}
impl PipelineCache {
    pub(super) fn get(&mut self, key: u64) -> Option<Cached> {
        if let Some(value) = self.entries.get(&key) {
            self.stats.hits += 1;
            Some(value.clone())
        } else {
            self.stats.misses += 1;
            None
        }
    }
    pub(super) fn insert(&mut self, key: u64, value: Cached, max: usize) {
        if value.is_err() {
            self.stats.failures += 1;
        }
        while self.order.len() >= max {
            let oldest = self.order.pop_front().unwrap();
            self.entries.remove(&oldest);
            self.stats.evictions += 1;
        }
        self.entries.insert(key, value);
        self.order.push_back(key);
        self.stats.entries = self.entries.len();
    }
    pub(super) fn stats(&self) -> PipelineStats {
        self.stats
    }
}

/// Limits applied in addition to the device's hardware limits. This is a
/// budget for scrapsUI resources. Raw wgpu calls are controlled by the host.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct GpuLimits {
    pub max_texture_dimension: u32,
    pub max_offscreen_dimension: u32,
    pub max_bind_groups: u32,
    pub max_uniform_buffer_binding_size: u64,
    pub max_storage_buffer_binding_size: u64,
    pub pipeline_cache_entries: usize,
    pub max_shader_diagnostics: usize,
}
impl Default for GpuLimits {
    fn default() -> Self {
        Self {
            max_texture_dimension: 16384,
            max_offscreen_dimension: 16384,
            max_bind_groups: 4,
            max_uniform_buffer_binding_size: 64 << 10,
            max_storage_buffer_binding_size: 64 << 20,
            pipeline_cache_entries: 256,
            max_shader_diagnostics: 32,
        }
    }
}
impl GpuLimits {
    pub fn parse(json: &str) -> Result<Self> {
        let value: Self = serde_json::from_str(json)?;
        value.validate()?;
        Ok(value)
    }
    pub fn load(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        Self::parse(
            &std::fs::read_to_string(path)
                .with_context(|| format!("reading {}", path.display()))?,
        )
        .with_context(|| format!("invalid GPU settings in {}", path.display()))
    }
    pub fn validate(&self) -> Result<()> {
        macro_rules! range {
            ($name:ident,$low:expr,$high:expr) => {
                ensure!(
                    ($low..=$high).contains(&self.$name),
                    "{} must be between {} and {}",
                    stringify!($name),
                    $low,
                    $high
                )
            };
        }
        range!(max_texture_dimension, 16, 16384);
        range!(max_offscreen_dimension, 16, 16384);
        range!(max_bind_groups, 1, 8);
        range!(max_uniform_buffer_binding_size, 64u64, 1u64 << 20);
        range!(max_storage_buffer_binding_size, 64u64, 1u64 << 30);
        range!(pipeline_cache_entries, 1, 65536);
        range!(max_shader_diagnostics, 1, 256);
        Ok(())
    }
}
/// Adapter selection and resource budgets for windowed and embedded renderers.
#[derive(Clone, Debug)]
pub struct GpuOptions {
    pub limits: GpuLimits,
    /// Case-insensitive substring. An unmatched preference returns an error.
    pub adapter_name: Option<String>,
    pub power_preference: w::PowerPreference,
    pub force_fallback_adapter: bool,
    /// Request a native pipeline cache when offered by the adapter.
    pub driver_cache: bool,
}
impl Default for GpuOptions {
    fn default() -> Self {
        Self {
            limits: GpuLimits::default(),
            adapter_name: None,
            power_preference: w::PowerPreference::LowPower,
            force_fallback_adapter: false,
            driver_cache: true,
        }
    }
}
impl GpuOptions {
    pub fn from_env() -> Result<Self> {
        let mut options = Self::default();
        if let Some(path) = std::env::var_os("SCRAPS_UI_GPU_LIMITS").filter(|v| !v.is_empty()) {
            options.limits = GpuLimits::load(path)?;
        }
        options.adapter_name = std::env::var("WGPU_ADAPTER_NAME")
            .ok()
            .filter(|name| !name.is_empty());
        if let Some(preference) = w::PowerPreference::from_env() {
            options.power_preference = preference;
        }
        Ok(options)
    }
}

impl Gpu {
    /// Native driver data is backend-dependent. The in-memory cache works on every device.
    pub fn driver_cache_key(&self) -> Option<String> {
        if !self.device.features().contains(w::Features::PIPELINE_CACHE) {
            return None;
        }
        w::util::pipeline_cache_key(&self.adapter.get_info())
    }
    /// Save the device's native pipeline data. A return value of false means
    /// that no driver data is available. No files are created in that case.
    pub fn save_driver_cache(&self, directory: impl AsRef<Path>) -> Result<bool> {
        let Some(name) = self.driver_cache_key() else {
            return Ok(false);
        };
        let Some(bytes) = self
            .driver
            .borrow()
            .as_ref()
            .and_then(w::PipelineCache::get_data)
        else {
            return Ok(false);
        };
        let directory = directory.as_ref();
        std::fs::create_dir_all(directory)?;
        let mut temp = tempfile::NamedTempFile::new_in(directory)?;
        use std::io::Write;
        temp.write_all(&bytes)?;
        temp.flush()?;
        temp.persist(directory.join(name))?;
        Ok(true)
    }
    /// Restore native pipeline data from a private, trusted application cache.
    /// Call this before constructing a renderer. Missing files and unsupported
    /// adapters return false. The device can fall back after a driver change.
    ///
    /// # Safety
    /// The directory and files must be trusted. The bytes must come unmodified
    /// from a previous [Gpu::save_driver_cache] call, as required by wgpu.
    pub unsafe fn restore_driver_cache(&self, directory: impl AsRef<Path>) -> Result<bool> {
        let Some(name) = self.driver_cache_key() else {
            return Ok(false);
        };
        let bytes = match std::fs::read(directory.as_ref().join(name)) {
            Ok(d) => d,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Err(e) => return Err(e.into()),
        };
        // SAFETY: the caller guarantees the provenance of the driver data.
        let driver = self.validated("restore native pipeline cache", || unsafe {
            self.device
                .create_pipeline_cache(&w::PipelineCacheDescriptor {
                    label: Some("scrapsUI"),
                    data: Some(&bytes),
                    fallback: true,
                })
        })?;
        self.driver.replace(Some(driver));
        Ok(true)
    }
}

#[test]
fn rejects_unknown_and_invalid_budgets() {
    assert_eq!(GpuLimits::parse("{}").unwrap(), GpuLimits::default());
    for input in [
        r#"{"max_offscreen_dimension":0}"#,
        r#"{"max_shader_diagnostics":257}"#,
        r#"{"pipeline_cache_entres":12}"#,
        r#"{"max_bind_groups":-1}"#,
    ] {
        assert!(GpuLimits::parse(input).is_err());
    }
}
