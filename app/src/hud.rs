use chrono::{DateTime, FixedOffset, Local, NaiveDate};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime};

const INPUT_CUTOFF: u64 = 272_000;
const MAX_LINE: usize = 1024 * 1024;
const MAX_FILES: usize = 4096;
const MAX_READ_PER_POLL: u64 = 64 * 1024 * 1024;
const MAX_RESPONSE_IDS: usize = 65_536;
const SESSION_LOOKBACK_DAYS: u64 = 7;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Usage {
    /// Codex input token count already includes `cached` (and any `cache_write` reported inside input).
    pub input: u64,
    pub cached: u64,
    /// Prompt cache creation / write tokens (`cache_creation_input_tokens` / `cache_write_input_tokens` / `cache_write_tokens`).
    pub cache_write: u64,
    pub output: u64,
    pub total: u64,
}

impl Usage {
    pub fn from_json(v: &Value) -> Self {
        fn number_any(v: &Value, keys: &[&str]) -> u64 {
            keys.iter()
                .find_map(|k| v.get(*k).and_then(Value::as_u64))
                .unwrap_or(0)
        }
        Self {
            input: number_any(v, &["inputTokens", "input_tokens"]),
            cached: number_any(v, &["cachedInputTokens", "cached_input_tokens"]),
            cache_write: number_any(
                v,
                &[
                    "cacheCreationInputTokens",
                    "cache_creation_input_tokens",
                    "cacheWriteInputTokens",
                    "cache_write_input_tokens",
                    "cacheWriteTokens",
                    "cache_write_tokens",
                ],
            ),
            output: number_any(v, &["outputTokens", "output_tokens"]),
            total: number_any(v, &["totalTokens", "total_tokens"]),
        }
    }

    pub fn difference(self, baseline: Self) -> Self {
        Self {
            input: self.input.saturating_sub(baseline.input),
            cached: self.cached.saturating_sub(baseline.cached),
            cache_write: self.cache_write.saturating_sub(baseline.cache_write),
            output: self.output.saturating_sub(baseline.output),
            total: self.total.saturating_sub(baseline.total),
        }
    }
}

/// Per-model token pricing (`$/1M` tokens: input / output / cache read / cache write).
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ModelRates {
    pub input: f64,
    pub output: f64,
    pub cache_read: f64,
    pub cache_write: f64,
}

impl Default for ModelRates {
    fn default() -> Self {
        Self {
            input: 0.064,
            output: 0.32,
            cache_read: 0.0064,
            cache_write: 0.064,
        }
    }
}

impl ModelRates {
    pub const fn new(input: f64, output: f64, cache_read: f64, cache_write: f64) -> Self {
        Self {
            input,
            output,
            cache_read,
            cache_write,
        }
    }

    pub fn is_valid(self) -> bool {
        self.input.is_finite()
            && self.output.is_finite()
            && self.cache_read.is_finite()
            && self.cache_write.is_finite()
            && self.input >= 0.0
            && self.output >= 0.0
            && self.cache_read >= 0.0
            && self.cache_write >= 0.0
    }

    /// Formats the 4 rates concisely as `$in / $out / $read / $write`.
    pub fn format_slash(self) -> String {
        format!(
            "${} / ${} / ${} / ${}",
            format_rate(self.input),
            format_rate(self.output),
            format_rate(self.cache_read),
            format_rate(self.cache_write)
        )
    }
}

/// Formats a `$/1M` rate without dropping significant fractional digits or leaving trailing zeros.
pub fn format_rate(v: f64) -> String {
    let s = format!("{v:.6}");
    let trimmed = s.trim_end_matches('0').trim_end_matches('.');
    if trimmed.is_empty() || trimmed == "-0" {
        "0".to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// Formats a dollar amount cleanly (`$2.65`, or 4 decimals for small non-zero values).
pub fn format_usd(v: f64) -> String {
    let abs = v.abs();
    if abs > 0.0 && abs < 0.01 {
        format!("${abs:.4}")
    } else {
        format!("${abs:.2}")
    }
}

/// Formats a token count compactly without units (`842`, `1.25K`, `45.3K`, `1.45M`).
pub fn format_tokens(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.2}M", n as f64 / 1_000_000.0)
    } else if n >= 10_000 {
        format!("{:.1}K", n as f64 / 1_000.0)
    } else if n >= 1_000 {
        format!("{:.2}K", n as f64 / 1_000.0)
    } else {
        n.to_string()
    }
}

/// Active base tariff mode selected in `Page::Usage`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PricingMode {
    Official,
    #[default]
    Custom,
}

/// Default per-image generation rate (`gpt-image-2`, USD per image).
pub const DEFAULT_IMAGE_RATE: f64 = 0.0529;
pub const OFFICIAL_IMAGE_RATE: f64 = 0.0529;
pub const IMAGE_MODEL_SLUG: &str = "gpt-image-2";

/// Official OpenAI API per-model tariff table (`$/1M` tokens: input / output / cache read / cache write).
pub const OFFICIAL_MODEL_RATES: &[(&str, ModelRates)] = &[
    ("gpt-6.3-astra", ModelRates::new(8.0, 40.0, 0.40, 8.0)),
    ("gpt-6.2-astra", ModelRates::new(8.0, 40.0, 0.40, 8.0)),
    ("gpt-6.2-sol", ModelRates::new(2.0, 10.0, 0.10, 2.0)),
    ("gpt-6.1-sol", ModelRates::new(2.0, 10.0, 0.20, 2.50)),
    ("gpt-6.1-terra", ModelRates::new(1.0, 5.0, 0.10, 1.25)),
    ("gpt-6-astra", ModelRates::new(8.0, 40.0, 0.80, 10.0)),
    ("gpt-6-sol", ModelRates::new(2.0, 10.0, 0.20, 2.50)),
    ("gpt-6-luna", ModelRates::new(0.10, 0.50, 0.01, 0.125)),
    ("gpt-5.6", ModelRates::new(2.0, 10.0, 0.20, 2.50)),
    ("gpt-5.6-sol", ModelRates::new(4.0, 20.0, 0.40, 5.0)),
    ("gpt-5.6-terra", ModelRates::new(2.0, 12.0, 0.20, 2.50)),
    ("gpt-5.6-luna", ModelRates::new(0.20, 1.20, 0.02, 0.25)),
    ("codex-auto-review", ModelRates::new(0.20, 1.20, 0.02, 0.25)),
];

/// User-supplied default per-model tariff table (`$/1M` tokens, ~−97% vs official OpenAI API).
pub const CUSTOM_DEFAULT_RATES: &[(&str, ModelRates)] = &[
    ("gpt-6.3-astra", ModelRates::new(0.2048, 1.02, 0.0205, 0.2048)),
    ("gpt-6.2-astra", ModelRates::new(0.2048, 1.02, 0.0205, 0.2048)),
    ("gpt-6.2-sol", ModelRates::new(0.064, 0.32, 0.0064, 0.064)),
    ("gpt-6.1-sol", ModelRates::new(0.064, 0.32, 0.0064, 0.08)),
    ("gpt-6.1-terra", ModelRates::new(0.032, 0.16, 0.0032, 0.04)),
    ("gpt-6-astra", ModelRates::new(0.256, 1.28, 0.0256, 0.32)),
    ("gpt-6-sol", ModelRates::new(0.064, 0.32, 0.0064, 0.08)),
    ("gpt-6-luna", ModelRates::new(0.0032, 0.016, 0.00032, 0.004)),
    ("gpt-5.6", ModelRates::new(0.064, 0.32, 0.0064, 0.08)),
    ("gpt-5.6-sol", ModelRates::new(0.128, 0.64, 0.0128, 0.16)),
    ("gpt-5.6-terra", ModelRates::new(0.064, 0.384, 0.0064, 0.08)),
    ("gpt-5.6-luna", ModelRates::new(0.0064, 0.0384, 0.00064, 0.008)),
    ("codex-auto-review", ModelRates::new(0.0064, 0.0384, 0.00064, 0.008)),
];

pub const DEFAULT_MODEL_RATES: &[(&str, ModelRates)] = CUSTOM_DEFAULT_RATES;

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct PricingConfig {
    /// Active base tariff mode (`custom` default = −97% rates from `5b44942`, `official` = OpenAI API).
    pub mode: PricingMode,
    /// Per-model custom rate overrides layered on top of the selected base mode.
    pub overrides: BTreeMap<String, ModelRates>,
    /// Editable per-image generation rate (`gpt-image-2`, USD per image).
    pub image_rate: f64,
}

impl Default for PricingConfig {
    fn default() -> Self {
        Self {
            mode: PricingMode::Custom,
            overrides: BTreeMap::new(),
            image_rate: DEFAULT_IMAGE_RATE,
        }
    }
}

impl PricingConfig {
    pub fn official_baseline() -> Self {
        Self {
            mode: PricingMode::Official,
            overrides: BTreeMap::new(),
            image_rate: OFFICIAL_IMAGE_RATE,
        }
    }

    pub fn base_table(&self) -> &'static [(&'static str, ModelRates)] {
        match self.mode {
            PricingMode::Official => OFFICIAL_MODEL_RATES,
            PricingMode::Custom => CUSTOM_DEFAULT_RATES,
        }
    }

    pub fn base_rates_for(&self, model: &str) -> Option<ModelRates> {
        match self.mode {
            PricingMode::Official => official_rates(model),
            PricingMode::Custom => custom_default_rates(model),
        }
    }

    pub fn rates_for(&self, model: &str) -> Option<ModelRates> {
        let key = model.trim().to_ascii_lowercase();
        if let Some(&custom) = self.overrides.get(&key) {
            return custom.is_valid().then_some(custom);
        }
        // Check substring/suffix match against overrides (e.g. dated snapshots or provider prefixes).
        if let Some((_, &custom)) = self
            .overrides
            .iter()
            .find(|(k, _)| !k.is_empty() && key.contains(k.as_str()))
        {
            return custom.is_valid().then_some(custom);
        }
        self.base_rates_for(&key)
    }

    pub fn effective_image_rate(&self) -> f64 {
        if self.image_rate.is_finite() && self.image_rate >= 0.0 {
            self.image_rate
        } else {
            match self.mode {
                PricingMode::Official => OFFICIAL_IMAGE_RATE,
                PricingMode::Custom => DEFAULT_IMAGE_RATE,
            }
        }
    }

    pub fn set_image_rate(&mut self, rate: f64) {
        if rate.is_finite() && rate >= 0.0 {
            self.image_rate = rate;
        }
    }

    pub fn reset_image_rate(&mut self) {
        self.image_rate = match self.mode {
            PricingMode::Official => OFFICIAL_IMAGE_RATE,
            PricingMode::Custom => DEFAULT_IMAGE_RATE,
        };
    }

    pub fn set_override(&mut self, model: &str, rates: ModelRates) {
        let key = model.trim().to_ascii_lowercase();
        if !key.is_empty() && rates.is_valid() {
            self.overrides.insert(key, rates);
        }
    }

    pub fn reset_model(&mut self, model: &str) {
        self.overrides.remove(&model.trim().to_ascii_lowercase());
    }

    /// Returns which rate columns (`[input, output, cache_read, cache_write]`)
    /// differ from the base tariff of the selected mode (`Official` or `Custom`).
    pub fn rates_diff(&self, model: &str) -> [bool; 4] {
        let diff = |actual: Option<f64>, base: Option<f64>| match (actual, base) {
            (Some(a), Some(b)) => (a - b).abs() > 1e-9,
            (Some(_), None) => true,
            _ => false,
        };
        let actual = self.rates_for(model);
        let base = self.base_rates_for(model);
        [
            diff(actual.map(|r| r.input), base.map(|b| b.input)),
            diff(actual.map(|r| r.output), base.map(|b| b.output)),
            diff(actual.map(|r| r.cache_read), base.map(|b| b.cache_read)),
            diff(actual.map(|r| r.cache_write), base.map(|b| b.cache_write)),
        ]
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SavingsSummary {
    pub current: f64,
    pub official: f64,
    pub saved: f64,
    pub percent: f64,
    pub unpriced: u64,
}

#[derive(Clone, Default, Debug)]
pub struct ModelTotals {
    pub requests: u64,
    pub cost: f64,
    pub normal_uncached: u64,
    pub normal_cached: u64,
    pub normal_cache_write: u64,
    pub normal_output: u64,
    pub long_uncached: u64,
    pub long_cached: u64,
    pub long_cache_write: u64,
    pub long_output: u64,
}

impl ModelTotals {
    pub fn cache_write_tokens(&self) -> u64 {
        self.normal_cache_write
            .saturating_add(self.long_cache_write)
    }

    pub fn cost_with(&self, model: &str, cfg: &PricingConfig) -> Option<f64> {
        let r = cfg.rates_for(model)?;
        let normal = (self.normal_uncached as f64 * r.input
            + self.normal_cached as f64 * r.cache_read
            + self.normal_cache_write as f64 * r.cache_write
            + self.normal_output as f64 * r.output)
            / 1_000_000.0;
        let long = (self.long_uncached as f64 * r.input * 2.0
            + self.long_cached as f64 * r.cache_read * 2.0
            + self.long_cache_write as f64 * r.cache_write * 2.0
            + self.long_output as f64 * r.output * 1.5)
            / 1_000_000.0;
        Some(normal + long)
    }
}

#[derive(Clone, Default, Debug)]
pub struct Totals {
    pub requests: u64,
    pub input: u64,
    pub cached: u64,
    pub cache_write: u64,
    pub output: u64,
    pub images: u64,
    pub cost: f64,
    pub unpriced: u64,
    pub long_hits: u64,
    pub models: BTreeMap<String, ModelTotals>,
}

impl Totals {
    pub fn add(&mut self, model: &str, usage: Usage) {
        self.requests = self.requests.saturating_add(1);
        self.input = self.input.saturating_add(usage.input);
        let cached = usage.cached.min(usage.input);
        self.cached = self.cached.saturating_add(cached);
        let remaining_input = usage.input.saturating_sub(cached);
        let cache_write = usage.cache_write;
        self.cache_write = self.cache_write.saturating_add(cache_write);
        self.output = self.output.saturating_add(usage.output);
        if usage.input > INPUT_CUTOFF {
            self.long_hits = self.long_hits.saturating_add(1);
        }
        let bucket =
            if model.len() <= 128 && (self.models.contains_key(model) || self.models.len() < 32) {
                model
            } else {
                "(other)"
            };
        let model_total = self.models.entry(bucket.to_owned()).or_default();
        model_total.requests = model_total.requests.saturating_add(1);
        let uncached = remaining_input.saturating_sub(cache_write);
        let is_long = usage.input > INPUT_CUTOFF;
        if is_long {
            model_total.long_uncached = model_total.long_uncached.saturating_add(uncached);
            model_total.long_cached = model_total.long_cached.saturating_add(cached);
            model_total.long_cache_write =
                model_total.long_cache_write.saturating_add(cache_write);
            model_total.long_output = model_total.long_output.saturating_add(usage.output);
        } else {
            model_total.normal_uncached = model_total.normal_uncached.saturating_add(uncached);
            model_total.normal_cached = model_total.normal_cached.saturating_add(cached);
            model_total.normal_cache_write =
                model_total.normal_cache_write.saturating_add(cache_write);
            model_total.normal_output = model_total.normal_output.saturating_add(usage.output);
        }
        let Some(r) = default_rates(model) else {
            self.unpriced = self.unpriced.saturating_add(1);
            return;
        };
        let multiplier = if is_long { 2.0 } else { 1.0 };
        let cost = (uncached as f64 * r.input
            + cached as f64 * r.cache_read
            + cache_write as f64 * r.cache_write)
            / 1_000_000.0
            * multiplier
            + usage.output as f64 * r.output / 1_000_000.0 * if is_long { 1.5 } else { 1.0 };
        self.cost += cost;
        model_total.cost += cost;
    }

    pub fn add_images(&mut self, count: u64) {
        if count == 0 {
            return;
        }
        self.images = self.images.saturating_add(count);
        self.cost += count as f64 * DEFAULT_IMAGE_RATE;
    }

    /// Recomputes total cost and unpriced request count for the active pricing configuration.
    pub fn effective_cost(&self, cfg: &PricingConfig) -> (f64, u64) {
        let mut total_cost = self.images as f64 * cfg.effective_image_rate();
        let mut unpriced = 0u64;
        for (name, model) in &self.models {
            if model.requests == 0 {
                continue;
            }
            match model.cost_with(name, cfg) {
                Some(c) => total_cost += c,
                None => unpriced = unpriced.saturating_add(model.requests),
            }
        }
        (total_cost, unpriced)
    }

    /// Compares current spend against the official OpenAI API baseline.
    pub fn savings_vs_official(&self, cfg: &PricingConfig) -> SavingsSummary {
        let (current, unpriced) = self.effective_cost(cfg);
        let (official, _) = self.effective_cost(&PricingConfig::official_baseline());
        let saved = official - current;
        let percent = if official > 0.0 {
            (saved / official) * 100.0
        } else {
            0.0
        };
        SavingsSummary {
            current,
            official,
            saved,
            percent,
            unpriced,
        }
    }

    pub fn cache_rate(&self) -> f64 {
        if self.input == 0 {
            0.0
        } else {
            self.cached.min(self.input) as f64 / self.input as f64
        }
    }

    pub fn merge(&mut self, other: &Self) {
        self.requests = self.requests.saturating_add(other.requests);
        self.input = self.input.saturating_add(other.input);
        self.cached = self.cached.saturating_add(other.cached);
        self.cache_write = self.cache_write.saturating_add(other.cache_write);
        self.output = self.output.saturating_add(other.output);
        self.images = self.images.saturating_add(other.images);
        self.cost += other.cost;
        self.unpriced = self.unpriced.saturating_add(other.unpriced);
        self.long_hits = self.long_hits.saturating_add(other.long_hits);
        for (name, model) in &other.models {
            let target = self.models.entry(name.clone()).or_default();
            target.requests = target.requests.saturating_add(model.requests);
            target.cost += model.cost;
            target.normal_uncached = target.normal_uncached.saturating_add(model.normal_uncached);
            target.normal_cached = target.normal_cached.saturating_add(model.normal_cached);
            target.normal_cache_write = target
                .normal_cache_write
                .saturating_add(model.normal_cache_write);
            target.normal_output = target.normal_output.saturating_add(model.normal_output);
            target.long_uncached = target.long_uncached.saturating_add(model.long_uncached);
            target.long_cached = target.long_cached.saturating_add(model.long_cached);
            target.long_cache_write = target
                .long_cache_write
                .saturating_add(model.long_cache_write);
            target.long_output = target.long_output.saturating_add(model.long_output);
        }
    }
}

fn lookup_rates(table: &[(&str, ModelRates)], model: &str) -> Option<ModelRates> {
    let m = model.trim().to_ascii_lowercase();
    if m.is_empty() || m == "(other)" {
        return None;
    }
    if let Some((_, rates)) = table.iter().find(|(slug, _)| *slug == m) {
        return Some(*rates);
    }
    let slug = if m.contains("gpt-6.3-astra") || m.contains("gpt-6.2-astra") {
        "gpt-6.3-astra"
    } else if m.contains("gpt-6-astra") || m.contains("astra") {
        "gpt-6-astra"
    } else if m.contains("gpt-6.2-sol") {
        "gpt-6.2-sol"
    } else if m.contains("gpt-6.1-sol") || m.contains("gpt-6-sol") {
        "gpt-6.1-sol"
    } else if m.contains("gpt-6.1-terra") {
        "gpt-6.1-terra"
    } else if m.contains("gpt-6-luna") {
        "gpt-6-luna"
    } else if m.contains("gpt-5.6-sol") {
        "gpt-5.6-sol"
    } else if m.contains("gpt-5.6-terra") {
        "gpt-5.6-terra"
    } else if m.contains("gpt-5.6-luna") || m.contains("codex-auto-review") {
        "gpt-5.6-luna"
    } else if m.contains("gpt-5.6") {
        "gpt-5.6"
    } else {
        return None;
    };
    table.iter().find(|(k, _)| *k == slug).map(|(_, r)| *r)
}

/// Official OpenAI API rates (`$/1M` tokens), with exact slug match followed by alias/snapshot match.
pub fn official_rates(model: &str) -> Option<ModelRates> {
    lookup_rates(OFFICIAL_MODEL_RATES, model)
}

/// User-supplied default rates (`$/1M` tokens, ~−97% vs official OpenAI API).
pub fn custom_default_rates(model: &str) -> Option<ModelRates> {
    lookup_rates(CUSTOM_DEFAULT_RATES, model)
}

/// Default rates (`$/1M` tokens) matching the user's configured provider table,
/// with exact slug match followed by family/snapshot/provider-prefix matching.
pub fn default_rates(model: &str) -> Option<ModelRates> {
    custom_default_rates(model)
}

#[derive(Clone, Default, Debug)]
pub struct Snapshot {
    pub proxy: Option<ProxyStats>,
    pub proxy_owned: bool,
    pub today: Totals,
    pub session: Totals,
    pub last_total: Usage,
    pub context_tokens: u64,
    pub files: usize,
    pub errors: u64,
    pub warning: String,
}

#[derive(Clone, Debug, serde::Deserialize)]
pub struct ProxyStats {
    pub retries_429: u64,
    pub blocked_268k: u64,
    pub last_latency_ms: Option<f64>,
}

#[derive(Default)]
struct LogTotals {
    lifetime: Totals,
    by_day: HashMap<NaiveDate, Totals>,
}

impl LogTotals {
    fn add(
        &mut self,
        model: &str,
        usage: Usage,
        timestamp: Option<DateTime<FixedOffset>>,
        day: NaiveDate,
    ) {
        self.lifetime.add(model, usage);
        // A poll can start just before midnight and read a line appended just after it.
        if let Some(date) = timestamp.map(|time| time.with_timezone(&Local).date_naive())
            && (date == day || Some(date) == day.succ_opt())
        {
            self.by_day.entry(date).or_default().add(model, usage);
        }
    }
}

#[derive(Default)]
struct FileState {
    has_records: bool,
    skip_line: bool,
    offset: u64,
    created: Option<SystemTime>,
    partial: Vec<u8>,
    model: String,
    legacy_last: Usage,
    day: NaiveDate,
    legacy: LogTotals,
    records: LogTotals,
    images_lifetime: u64,
    images_by_day: HashMap<NaiveDate, u64>,
    last_total: Usage,
    last_context_tokens: u64,
    last_timestamp: Option<DateTime<FixedOffset>>,
    errors: u64,
}

impl FileState {
    fn reset(&mut self) {
        *self = Self::default();
    }

    fn record_images(
        &mut self,
        count: u64,
        timestamp: Option<DateTime<FixedOffset>>,
    ) {
        if count == 0 {
            return;
        }
        self.images_lifetime = self.images_lifetime.saturating_add(count);
        if let Some(date) = timestamp.map(|time| time.with_timezone(&Local).date_naive())
            && (date == self.day || Some(date) == self.day.succ_opt())
        {
            *self.images_by_day.entry(date).or_default() += count;
        }
    }

    fn seen_insert(
        id: &str,
        source: &Path,
        seen_global: &mut HashMap<String, PathBuf>,
        order: &mut VecDeque<(String, PathBuf)>,
    ) -> bool {
        if seen_global.contains_key(id) {
            return false;
        }
        seen_global.insert(id.to_owned(), source.to_owned());
        order.push_back((id.to_owned(), source.to_owned()));
        if order.len() > MAX_RESPONSE_IDS
            && let Some((old, _)) = order.pop_front()
        {
            seen_global.remove(&old);
        }
        true
    }

    fn line(
        &mut self,
        bytes: &[u8],
        owner: &str,
        source: &Path,
        seen_global: &mut HashMap<String, PathBuf>,
        order: &mut VecDeque<(String, PathBuf)>,
    ) {
        let Ok(value) = serde_json::from_slice::<Value>(bytes) else {
            self.errors += 1;
            return;
        };
        let timestamp = value.get("timestamp").and_then(Value::as_str).unwrap_or("");
        let kind = value.get("type").and_then(Value::as_str).unwrap_or("");
        let payload = value.get("payload").unwrap_or(&Value::Null);
        match kind {
            "turn_context" => {
                if let Some(model) = payload.get("model").and_then(Value::as_str) {
                    self.model = model.to_owned();
                }
            }
            "response_item" => {
                let item_type = payload.get("type").and_then(Value::as_str).unwrap_or("");
                if item_type == "image_generation_call" {
                    let status = payload.get("status").and_then(Value::as_str).unwrap_or("");
                    if matches!(status, "failed" | "canceled" | "cancelled" | "in_progress" | "generating" | "queued") {
                        return;
                    }
                    let id = payload
                        .get("id")
                        .or_else(|| payload.get("call_id"))
                        .or_else(|| payload.get("callId"))
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    if !id.is_empty() {
                        if id.len() > 256 {
                            self.errors += 1;
                            return;
                        }
                        if !Self::seen_insert(&format!("img:{id}"), source, seen_global, order) {
                            return;
                        }
                    }
                    let count = payload
                        .get("image_count")
                        .or_else(|| payload.get("imageCount"))
                        .or_else(|| payload.get("n"))
                        .and_then(Value::as_u64)
                        .unwrap_or(1)
                        .max(1);
                    let ts = DateTime::parse_from_rfc3339(timestamp).ok();
                    self.record_images(count, ts);
                }
            }
            "token_usage_record" => {
                if payload
                    .get("thread_id")
                    .or_else(|| payload.get("threadId"))
                    .and_then(Value::as_str)
                    .is_some_and(|id| id != owner)
                {
                    return;
                }
                self.has_records = true;
                let response_id = payload
                    .get("response_id")
                    .or_else(|| payload.get("responseId"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                if !response_id.is_empty() {
                    if response_id.len() > 256 {
                        self.errors += 1;
                        return;
                    }
                    if !Self::seen_insert(response_id, source, seen_global, order) {
                        return;
                    }
                }
                let model = payload
                    .get("model")
                    .and_then(Value::as_str)
                    .unwrap_or(&self.model)
                    .to_owned();
                let is_image_model = model.to_ascii_lowercase().contains("gpt-image");
                let usage_val = payload.get("usage").unwrap_or(&Value::Null);
                let usage = Usage::from_json(usage_val);
                let timestamp = DateTime::parse_from_rfc3339(timestamp).ok();
                let explicit_images = payload
                    .get("image_count")
                    .or_else(|| payload.get("imageCount"))
                    .or_else(|| usage_val.get("image_count"))
                    .or_else(|| usage_val.get("imageCount"))
                    .or_else(|| usage_val.get("images"))
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                if explicit_images > 0 {
                    self.record_images(explicit_images, timestamp);
                } else if is_image_model {
                    self.record_images(1, timestamp);
                }
                if !(is_image_model && usage.total == 0) {
                    self.records.add(&model, usage, timestamp, self.day);
                }
                self.last_context_tokens = usage.total;
                if let Some(total) = payload.get("thread_token_usage") {
                    self.last_total = Usage::from_json(total);
                }
                self.last_timestamp = timestamp;
            }
            "event_msg" => match payload.get("type").and_then(Value::as_str) {
                Some("token_count") => {
                    if self.has_records {
                        return;
                    }
                    let info = payload.get("info").unwrap_or(&Value::Null);
                    let total =
                        Usage::from_json(info.get("total_token_usage").unwrap_or(&Value::Null));
                    // A resumed/forked log may begin with lifetime totals from a previous day.
                    let delta = if self.legacy_last.total == 0 {
                        Usage::from_json(info.get("last_token_usage").unwrap_or(&Value::Null))
                    } else {
                        total.difference(self.legacy_last)
                    };
                    self.legacy_last = total;
                    let timestamp = DateTime::parse_from_rfc3339(timestamp).ok();
                    if delta.total > 0 || delta.cache_write > 0 {
                        self.legacy.add(&self.model, delta, timestamp, self.day);
                    }
                    if let Some(total) = info.get("total_token_usage") {
                        self.last_total = Usage::from_json(total);
                    }
                    if let Some(last) = info.get("last_token_usage") {
                        self.last_context_tokens = Usage::from_json(last).total;
                    }
                    self.last_timestamp = timestamp;
                }
                Some("image_generation" | "image_generation_end" | "image_generated") => {
                    let status = payload.get("status").and_then(Value::as_str).unwrap_or("");
                    if matches!(status, "failed" | "canceled" | "cancelled" | "in_progress" | "generating" | "queued") {
                        return;
                    }
                    let id = payload
                        .get("id")
                        .or_else(|| payload.get("call_id"))
                        .or_else(|| payload.get("callId"))
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    if !id.is_empty() {
                        if id.len() > 256 {
                            self.errors += 1;
                            return;
                        }
                        if !Self::seen_insert(&format!("img:{id}"), source, seen_global, order) {
                            return;
                        }
                    }
                    let count = payload
                        .get("image_count")
                        .or_else(|| payload.get("imageCount"))
                        .or_else(|| payload.get("count"))
                        .and_then(Value::as_u64)
                        .unwrap_or(1)
                        .max(1);
                    let ts = DateTime::parse_from_rfc3339(timestamp).ok();
                    self.record_images(count, ts);
                }
                _ => {}
            },
            _ => {}
        }
    }

    fn append(
        &mut self,
        data: &[u8],
        owner: &str,
        source: &Path,
        seen_global: &mut HashMap<String, PathBuf>,
        order: &mut VecDeque<(String, PathBuf)>,
    ) {
        for chunk in data.split_inclusive(|b| *b == b'\n') {
            if self.skip_line {
                if chunk.last() == Some(&b'\n') {
                    self.skip_line = false;
                }
                continue;
            }
            if self.partial.len().saturating_add(chunk.len()) > MAX_LINE {
                self.partial.clear();
                self.skip_line = chunk.last() != Some(&b'\n');
                self.errors += 1;
                continue;
            }
            self.partial.extend_from_slice(chunk);
            if self.partial.last() == Some(&b'\n') {
                let end = self.partial.len() - 1;
                let mut line = std::mem::take(&mut self.partial);
                line.truncate(end);
                self.line(
                    line.strip_suffix(b"\r").unwrap_or(&line),
                    owner,
                    source,
                    seen_global,
                    order,
                );
            }
        }
    }

    fn totals(&self) -> &LogTotals {
        if self.has_records {
            &self.records
        } else {
            &self.legacy
        }
    }
}

fn log_paths(sessions: &Path, day: NaiveDate) -> impl Iterator<Item = PathBuf> {
    fs::read_dir(sessions.join(day.format("%Y/%m/%d").to_string()))
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "jsonl")
        })
        .take(MAX_FILES * 4)
}

struct ThreadSearch {
    id: String,
    day: NaiveDate,
    path: Option<PathBuf>,
}

#[derive(Default)]
struct LogReader {
    files: HashMap<PathBuf, FileState>,
    seen_global: HashMap<String, PathBuf>,
    order: VecDeque<(String, PathBuf)>,
    selected: Option<ThreadSearch>,
}

impl LogReader {
    fn selected_log(
        &mut self,
        sessions: &Path,
        day: NaiveDate,
        paths: &[PathBuf],
        wanted: Option<&str>,
    ) -> Option<PathBuf> {
        let Some(id) = wanted else {
            self.selected = None;
            return None;
        };
        let cached = self.selected.as_ref().filter(|search| search.id == id);
        if let Some(path) = cached
            .and_then(|search| search.path.as_ref())
            .filter(|path| path.is_file())
        {
            return Some(path.clone());
        }
        let path = paths
            .iter()
            .rev()
            .find(|path| owner_id(path).as_deref() == Some(id))
            .cloned()
            .or_else(|| {
                if cached.is_some_and(|search| search.day == day && search.path.is_none()) {
                    return None;
                }
                (2..=SESSION_LOOKBACK_DAYS)
                    .filter_map(|ago| day.checked_sub_days(chrono::Days::new(ago)))
                    .find_map(|date| {
                        log_paths(sessions, date).find(|path| owner_id(path).as_deref() == Some(id))
                    })
            });
        self.selected = Some(ThreadSearch {
            id: id.to_owned(),
            day,
            path: path.clone(),
        });
        path
    }

    fn poll(&mut self, sessions: &Path, day: NaiveDate, wanted: Option<&str>) -> Snapshot {
        let mut paths: Vec<_> = [day.pred_opt(), Some(day)]
            .into_iter()
            .flatten()
            .flat_map(|date| log_paths(sessions, date))
            .collect();
        paths.sort();
        let selected = self.selected_log(sessions, day, &paths, wanted);
        let mut snapshot = Snapshot::default();
        if paths.len() > MAX_FILES {
            snapshot.warning = format!("Показаны последние журналы · {MAX_FILES}");
            paths.drain(..paths.len() - MAX_FILES);
        }
        let daily: HashSet<_> = paths.iter().cloned().collect();
        if let Some(path) = selected.filter(|path| !daily.contains(path)) {
            paths.push(path);
            paths.sort();
        }
        let retained_count = self.files.len();
        let active: HashSet<_> = paths.iter().collect();
        self.files.retain(|path, _| active.contains(path));
        if self.files.len() < retained_count {
            self.order.retain(|(_, path)| active.contains(path));
            self.seen_global.retain(|_, path| active.contains(path));
        }
        let mut latest_timestamp = None;
        let mut remaining = MAX_READ_PER_POLL;
        let mut partial_budget = 4 * 1024 * 1024usize;
        for path in paths {
            if remaining == 0 {
                snapshot.warning = "Лимит чтения журналов · 64 МиБ за цикл".into();
            }
            let Some(owner) = owner_id(&path) else {
                continue;
            };
            let state = self.files.entry(path.clone()).or_default();
            let Ok(meta) = fs::metadata(&path) else {
                snapshot.errors += 1;
                continue;
            };
            let created = meta.created().ok();
            if meta.len() < state.offset
                || (state.created.is_some() && created.is_some() && state.created != created)
            {
                self.order.retain(|(_, source)| source != &path);
                self.seen_global.retain(|_, source| source != &path);
                state.reset();
            }
            state.created = created;
            if state.day != day {
                for totals in [&mut state.legacy, &mut state.records] {
                    totals
                        .by_day
                        .retain(|date, _| *date == day || Some(*date) == day.succ_opt());
                }
                state
                    .images_by_day
                    .retain(|date, _| *date == day || Some(*date) == day.succ_opt());
                state.day = day;
            }
            while remaining > 0 && meta.len() > state.offset {
                let count = (meta.len() - state.offset).min(remaining).min(256 * 1024) as usize;
                if let Ok(mut file) = File::open(&path)
                    && file.seek(SeekFrom::Start(state.offset)).is_ok()
                {
                    let mut data = vec![0; count];
                    match file.read(&mut data) {
                        Ok(0) => break,
                        Ok(n) => {
                            data.truncate(n);
                            state.offset += n as u64;
                            remaining -= n as u64;
                            state.append(
                                &data,
                                &owner,
                                &path,
                                &mut self.seen_global,
                                &mut self.order,
                            );
                            continue;
                        }
                        Err(_) => snapshot.errors += 1,
                    }
                }
                break;
            }
            if state.partial.len() > partial_budget {
                state.partial.clear();
                state.skip_line = true;
                state.errors += 1;
                snapshot.warning = "Лимит памяти для неполных строк · 4 МиБ".into();
            } else {
                partial_budget -= state.partial.len();
            }
            let totals = state.totals();
            if daily.contains(&path) {
                if let Some(today) = totals.by_day.get(&day) {
                    snapshot.today.merge(today);
                }
                if let Some(&images) = state.images_by_day.get(&day) {
                    snapshot.today.add_images(images);
                }
            }
            if Some(owner.as_str()) == wanted {
                snapshot.session.merge(&totals.lifetime);
                snapshot.session.add_images(state.images_lifetime);
                if state.last_timestamp >= latest_timestamp {
                    latest_timestamp = state.last_timestamp;
                    snapshot.last_total = state.last_total;
                    snapshot.context_tokens = state.last_context_tokens;
                }
            }
        }
        snapshot.files = self.files.len();
        snapshot.errors += self.files.values().map(|state| state.errors).sum::<u64>();
        snapshot
    }
}

#[derive(Default)]
pub struct HudReader {
    latest: Arc<Mutex<Snapshot>>,
    selected: Arc<Mutex<Option<String>>>,
    stop: Arc<AtomicBool>,
}

impl HudReader {
    pub fn spawn(
        home: PathBuf,
        poll_proxy: impl Fn() -> (Option<ProxyStats>, bool) + Send + 'static,
    ) -> Self {
        let latest = Arc::new(Mutex::new(Snapshot::default()));
        let selected = Arc::new(Mutex::new(None));
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, rx) = (latest.clone(), selected.clone());
        let stop_worker = stop.clone();
        let worker = thread::Builder::new()
            .name("codex-hud-jsonl".into())
            .spawn(move || {
                let sessions = home.join("sessions");
                let mut logs = LogReader::default();
                loop {
                    if stop_worker.load(Ordering::Relaxed) {
                        break;
                    }
                    let wanted = rx.lock().unwrap_or_else(|e| e.into_inner()).clone();
                    let mut snapshot =
                        logs.poll(&sessions, Local::now().date_naive(), wanted.as_deref());
                    (snapshot.proxy, snapshot.proxy_owned) = poll_proxy();
                    let selection = rx.lock().unwrap_or_else(|e| e.into_inner());
                    if selection.as_deref() != wanted.as_deref() {
                        snapshot.session = Totals::default();
                        snapshot.last_total = Usage::default();
                        snapshot.context_tokens = 0;
                    }
                    if let Ok(mut out) = tx.lock() {
                        *out = snapshot;
                    }
                    drop(selection);
                    for _ in 0..40 {
                        if stop_worker.load(Ordering::Relaxed) {
                            break;
                        }
                        thread::sleep(Duration::from_millis(100));
                    }
                }
            });
        if let Err(err) = worker {
            latest.lock().unwrap_or_else(|e| e.into_inner()).warning =
                format!("Журналы HUD недоступны · {err}");
        }
        Self {
            latest,
            selected,
            stop,
        }
    }

    pub fn set_thread(&self, id: Option<&str>) {
        let next = id.map(str::to_owned);
        let mut selected = self.selected.lock().unwrap_or_else(|e| e.into_inner());
        if *selected == next {
            return;
        }
        *selected = next;
        let mut latest = self.latest.lock().unwrap_or_else(|e| e.into_inner());
        latest.session = Totals::default();
        latest.last_total = Usage::default();
        latest.context_tokens = 0;
        drop(selected);
    }
    pub fn context_tokens(&self) -> u64 {
        self.latest
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .context_tokens
    }

    pub fn snapshot(&self) -> Snapshot {
        self.latest
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}

impl Drop for HudReader {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn owner_id(path: &Path) -> Option<String> {
    let name = path.file_stem()?.to_str()?;
    let rest = name.strip_prefix("rollout-")?;
    let parts: Vec<_> = rest.split('-').collect();
    // Timestamp consists of six pieces; the first UUID follows it.
    if parts.len() < 10 {
        return None;
    }
    let uuid = format!(
        "{}-{}-{}-{}-{}",
        parts[5],
        parts[6],
        parts[7],
        parts[8],
        parts[9].split('_').next()?
    );
    Some(uuid)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::time::UNIX_EPOCH;

    #[test]
    fn background_reader_reloads_a_truncated_log() {
        let owner = "01a28b60-8a0c-7a90-ac16-a2beeaa66fce";
        let root = std::env::temp_dir().join(format!(
            "hud-poll-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let folder = root
            .join("sessions")
            .join(Local::now().format("%Y/%m/%d").to_string());
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join(format!("rollout-2026-12-19T01-58-09-{owner}.jsonl"));
        let record = |id: &str, tokens: u64| {
            format!(
                "{}\n",
                json!({"type":"token_usage_record","timestamp":Local::now().to_rfc3339(),"payload":{"thread_id":owner,"response_id":id,"model":"gpt-6-luna","usage":{"input_tokens":tokens,"total_tokens":tokens},"thread_token_usage":{"input_tokens":tokens,"total_tokens":tokens}}})
            )
        };
        fs::write(
            &path,
            format!("{}{}\n", record("first", 100), " ".repeat(5000)),
        )
        .unwrap();
        let reader = HudReader::spawn(root.clone(), || (None, false));
        reader.set_thread(Some(owner));
        let wait = |input: u64| {
            let end = std::time::Instant::now() + Duration::from_secs(18);
            loop {
                let s = reader.snapshot();
                if s.session.input == input {
                    return s;
                }
                assert!(
                    std::time::Instant::now() < end,
                    "reader did not reach {input}: {s:?}"
                );
                thread::sleep(Duration::from_millis(50));
            }
        };
        assert_eq!(wait(100).context_tokens, 100);
        fs::write(&path, record("second", 20)).unwrap();
        let snapshot = wait(20);
        assert_eq!(snapshot.today.requests, 1);
        assert_eq!(snapshot.last_total.input, 20);
        drop(reader);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn inherited_lifetime_and_old_dates_do_not_inflate_today() {
        let mut state = FileState {
            day: Local::now().date_naive(),
            model: "gpt-6-luna".into(),
            ..Default::default()
        };
        let mut seen = HashMap::new();
        let mut order = VecDeque::new();
        let event = json!({"type":"event_msg","payload":{"type":"token_count","info":{
            "total_token_usage":{"input_tokens":999000,"total_tokens":999000},
            "last_token_usage":{"input_tokens":20,"total_tokens":20}}}});
        state.line(
            event.to_string().as_bytes(),
            "owner",
            Path::new("log"),
            &mut seen,
            &mut order,
        );
        assert_eq!(state.legacy.lifetime.input, 20);
        let old = json!({"type":"token_usage_record","timestamp":"2000-01-01T12:00:00Z","payload":{
            "thread_id":"owner","response_id":"old","model":"gpt-6-luna","usage":{"input_tokens":100,"total_tokens":100}}});
        state.line(
            old.to_string().as_bytes(),
            "owner",
            Path::new("log"),
            &mut seen,
            &mut order,
        );
        assert!(state.has_records);
        assert_eq!(state.totals().lifetime.requests, 1);
        assert!(state.totals().by_day.is_empty());
    }
    #[test]
    fn yesterday_log_keeps_session_and_counts_usage_after_local_midnight() {
        use chrono::TimeZone;

        let home = tempfile::tempdir().unwrap();
        let sessions = home.path().join("sessions");
        let today = NaiveDate::from_ymd_opt(2026, 12, 20).unwrap();
        let yesterday = today.pred_opt().unwrap();
        let owner = "01a28b60-8a0c-7a90-ac16-a2beeaa66fce";
        let folder = sessions.join(yesterday.format("%Y/%m/%d").to_string());
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join(format!("rollout-2026-12-19T23-58-09-{owner}.jsonl"));
        let record = |date: NaiveDate, hour, minute, id, tokens| {
            let timestamp = Local
                .from_local_datetime(&date.and_hms_opt(hour, minute, 0).unwrap())
                .single()
                .unwrap()
                .to_rfc3339();
            format!(
                "{}\n",
                json!({"type":"token_usage_record","timestamp":timestamp,"payload":{
                    "thread_id":owner,"response_id":id,"model":"gpt-6-luna",
                    "usage":{"input_tokens":tokens,"total_tokens":tokens}
                }})
            )
        };
        fs::write(&path, record(yesterday, 23, 59, "before", 100)).unwrap();
        let mut reader = LogReader::default();
        assert_eq!(
            reader.poll(&sessions, yesterday, Some(owner)).today.input,
            100
        );
        fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap()
            .write_all(record(today, 0, 0, "after", 200).as_bytes())
            .unwrap();
        assert_eq!(
            reader.poll(&sessions, yesterday, Some(owner)).today.input,
            100
        );
        let snapshot = reader.poll(&sessions, today, Some(owner));
        assert_eq!(snapshot.context_tokens, 200);
        assert_eq!(snapshot.session.requests, 2);
        assert_eq!(snapshot.today.requests, 1);
        assert!((snapshot.session.cost - 300.0 * 0.0032 / 1_000_000.0).abs() < 1e-12);
        assert!((snapshot.today.cost - 200.0 * 0.0032 / 1_000_000.0).abs() < 1e-12);
        let restarted = LogReader::default().poll(&sessions, today, Some(owner));
        assert_eq!(restarted.context_tokens, 200);
        assert_eq!(restarted.session.input, 300);
        assert_eq!(restarted.today.input, 200);
        let later = LogReader::default().poll(&sessions, today.succ_opt().unwrap(), Some(owner));
        assert_eq!(later.context_tokens, 200);
        assert_eq!(later.session.input, 300);
        assert_eq!(later.today.input, 0);
    }

    use std::io::Write;
    #[test]
    fn billing_boundary_and_unknown_model() {
        let mut t = Totals::default();
        t.add(
            "gpt-6.2-sol",
            Usage {
                input: 272_000,
                cached: 100_000,
                cache_write: 0,
                output: 1_000,
                total: 273_000,
            },
        );
        let at = t.cost;
        t.add(
            "gpt-6.2-sol",
            Usage {
                input: 272_001,
                cached: 100_000,
                cache_write: 0,
                output: 1_000,
                total: 273_001,
            },
        );
        assert!(t.cost > at);
        let above =
            ((172_001.0 * 0.064 + 100_000.0 * 0.0064) * 2.0 + 1000.0 * 0.32 * 1.5) / 1_000_000.0;
        assert!((t.cost - at - above).abs() < 1e-12);
        assert_eq!(t.long_hits, 1);
        assert_eq!(t.requests, 2);
        let old = t.cost;
        t.add(
            "unpriced-fixture-model",
            Usage {
                input: 100,
                cached: 0,
                cache_write: 0,
                output: 5,
                total: 105,
            },
        );
        assert_eq!(t.unpriced, 1);
        assert_eq!(t.cost, old);
    }
    #[test]
    fn both_sol_versions_have_the_same_tariff() {
        let usage = Usage {
            input: 100_000,
            cached: 24_000,
            cache_write: 0,
            output: 30,
            total: 100_030,
        };
        let mut legacy = Totals::default();
        let mut current = Totals::default();
        legacy.add("gpt-6.1-sol", usage);
        current.add("gpt-6.2-sol", usage);
        assert_eq!(legacy.unpriced, 0);
        assert_eq!(legacy.cost, current.cost);
    }

    #[test]
    fn cached_is_part_of_input_and_reasoning_is_output() {
        let usage = Usage::from_json(
            &json!({"input_tokens":100,"cached_input_tokens":40,"output_tokens":3,"reasoning_output_tokens":2,"total_tokens":105}),
        );
        let mut t = Totals::default();
        t.add("gpt-6-luna", usage);
        assert_eq!(t.cache_rate(), 0.4);
        assert_eq!(t.output, 3);
        let expected = (60.0 * 0.0032 + 40.0 * 0.00032 + 3.0 * 0.016) / 1_000_000.0;
        assert!((t.cost - expected).abs() < 1e-12);
        assert_eq!(
            Usage::from_json(&json!({"output_tokens":100,"reasoning_output_tokens":40})).output,
            100
        );
    }

    #[test]
    fn custom_per_model_override_updates_cost_instantly() {
        let mut t = Totals::default();
        t.add(
            "gpt-6.2-sol",
            Usage {
                input: 100_000,
                cached: 20_000,
                cache_write: 0,
                output: 50_000,
                total: 150_000,
            },
        );
        let mut cfg = PricingConfig::default();
        let (def_cost, def_unpriced) = t.effective_cost(&cfg);
        assert_eq!(def_unpriced, 0);
        // 80K * 0.064 + 20K * 0.0064 + 50K * 0.32 = 0.00512 + 0.000128 + 0.016 = 0.021248
        assert!((def_cost - 0.021248).abs() < 1e-9);

        cfg.set_override("gpt-6.2-sol", ModelRates::new(1.0, 4.0, 0.1, 1.25));
        let (cust_cost, cust_unpriced) = t.effective_cost(&cfg);
        assert_eq!(cust_unpriced, 0);
        // 80K * 1.0 + 20K * 0.1 + 50K * 4.0 = 0.08 + 0.002 + 0.20 = 0.282
        assert!((cust_cost - 0.282).abs() < 1e-9);

        // Other models keep their own default rates
        assert_eq!(
            cfg.rates_for("gpt-6.3-astra"),
            Some(ModelRates::new(0.2048, 1.02, 0.0205, 0.2048))
        );
        assert_eq!(
            cfg.rates_for("gpt-6.1-sol").map(|r| r.format_slash()).as_deref(),
            Some("$0.064 / $0.32 / $0.0064 / $0.08")
        );
        cfg.reset_model("gpt-6.2-sol");
        let (restored, _) = t.effective_cost(&cfg);
        assert!((restored - def_cost).abs() < 1e-12);
    }

    #[test]
    fn default_pricing_matches_snapshots_and_aliases() {
        assert_eq!(
            default_rates("gpt-6.2-sol-2026-12-01"),
            Some(ModelRates::new(0.064, 0.32, 0.0064, 0.064))
        );
        assert_eq!(
            default_rates("agentrouter/gpt-6.3-astra"),
            Some(ModelRates::new(0.2048, 1.02, 0.0205, 0.2048))
        );
        assert_eq!(
            default_rates("gpt-5.6-luna"),
            Some(ModelRates::new(0.0064, 0.0384, 0.00064, 0.008))
        );
        assert_eq!(default_rates("totally-unknown-xyz"), None);
    }
    #[test]
    fn usage_difference_saturates() {
        let a = Usage {
            input: 2,
            cached: 3,
            cache_write: 1,
            output: 4,
            total: 5,
        };
        let b = Usage {
            input: 3,
            cached: 1,
            cache_write: 4,
            output: 6,
            total: 4,
        };
        assert_eq!(
            a.difference(b),
            Usage {
                input: 0,
                cached: 2,
                cache_write: 0,
                output: 0,
                total: 1
            }
        );
    }

    #[test]
    fn official_custom_mode_switch_and_savings_calculation() {
        let mut t = Totals::default();
        t.add(
            "gpt-6.3-astra",
            Usage {
                input: 200_000,
                cached: 100_000,
                cache_write: 0,
                output: 10_000,
                total: 210_000,
            },
        );
        let mut cfg = PricingConfig::default();
        assert_eq!(cfg.mode, PricingMode::Custom);
        let s = t.savings_vs_official(&cfg);
        // Official: 100K*8 + 100K*0.4 + 10K*40 = 0.8 + 0.04 + 0.4 = 1.24
        assert!((s.official - 1.24).abs() < 1e-9);
        // Custom: 100K*0.2048 + 100K*0.0205 + 10K*1.02 = 0.02048 + 0.00205 + 0.0102 = 0.03273
        assert!((s.current - 0.03273).abs() < 1e-9);
        assert!((s.saved - (1.24 - 0.03273)).abs() < 1e-9);
        assert!(s.percent > 96.0 && s.percent < 98.5);

        // Switching to Official mode switches base rates, overrides stay on top.
        cfg.mode = PricingMode::Official;
        let (off_cost, _) = t.effective_cost(&cfg);
        assert!((off_cost - 1.24).abs() < 1e-9);
        assert_eq!(
            cfg.rates_for("gpt-6.2-sol"),
            Some(ModelRates::new(2.0, 10.0, 0.10, 2.0))
        );
        cfg.set_override("gpt-6.3-astra", ModelRates::new(4.0, 20.0, 0.20, 4.0));
        let (ovr_cost, _) = t.effective_cost(&cfg);
        assert!((ovr_cost - 0.62).abs() < 1e-9);
        assert_eq!(OFFICIAL_MODEL_RATES.len(), 13);
        assert_eq!(CUSTOM_DEFAULT_RATES.len(), 13);
    }

    #[test]
    fn cache_creation_tokens_billed_in_separate_bucket_with_long_multiplier() {
        let mut f = FileState {
            day: Local::now().date_naive(),
            model: "gpt-6.1-sol".into(),
            ..Default::default()
        };
        let owner = "01a28b60-8a0c-7a90-ac16-a2beeaa66fce";
        let source = Path::new("rollout-test.jsonl");
        let mut seen = HashMap::new();
        let mut order = VecDeque::new();
        let ts = Local::now().to_rfc3339();
        let normal = json!({
            "type": "token_usage_record",
            "timestamp": ts,
            "payload": {
                "thread_id": owner,
                "response_id": "cw-1",
                "model": "gpt-6.1-sol",
                "usage": {
                    "input_tokens": 100_000,
                    "cached_input_tokens": 20_000,
                    "cache_creation_input_tokens": 30_000,
                    "output_tokens": 10_000,
                    "total_tokens": 110_000
                }
            }
        });
        f.line(normal.to_string().as_bytes(), owner, source, &mut seen, &mut order);
        let cw2 = json!({
            "type": "token_usage_record",
            "timestamp": ts,
            "payload": {
                "thread_id": owner,
                "response_id": "cw-2",
                "model": "gpt-6.1-sol",
                "usage": {
                    "input_tokens": 300_000,
                    "cached_input_tokens": 0,
                    "cache_write_tokens": 100_000,
                    "output_tokens": 0,
                    "total_tokens": 300_000
                }
            }
        });
        f.line(cw2.to_string().as_bytes(), owner, source, &mut seen, &mut order);
        let m = f.records.lifetime.models.get("gpt-6.1-sol").unwrap();
        assert_eq!(m.normal_uncached, 50_000);
        assert_eq!(m.normal_cached, 20_000);
        assert_eq!(m.normal_cache_write, 30_000);
        assert_eq!(m.long_uncached, 200_000);
        assert_eq!(m.long_cache_write, 100_000);
        let expected_normal =
            (50_000.0 * 0.064 + 20_000.0 * 0.0064 + 30_000.0 * 0.08 + 10_000.0 * 0.32) / 1_000_000.0;
        let expected_long = (200_000.0 * 0.064 + 100_000.0 * 0.08) * 2.0 / 1_000_000.0;
        let (cost, _) = f.records.lifetime.effective_cost(&PricingConfig::default());
        assert!((cost - (expected_normal + expected_long)).abs() < 1e-12);
    }

    #[test]
    fn gpt_image_2_events_deduplicate_and_add_to_totals() {
        let mut f = FileState {
            day: Local::now().date_naive(),
            ..Default::default()
        };
        let owner = "owner";
        let source = Path::new("rollout-img.jsonl");
        let mut seen = HashMap::new();
        let mut order = VecDeque::new();
        let ts = Local::now().to_rfc3339();
        let call = json!({
            "type": "response_item",
            "timestamp": ts,
            "payload": {
                "type": "image_generation_call",
                "id": "ig_1",
                "status": "completed"
            }
        });
        f.line(call.to_string().as_bytes(), owner, source, &mut seen, &mut order);
        // Duplicate ID ignored
        f.line(call.to_string().as_bytes(), owner, source, &mut seen, &mut order);
        // Failed call ignored
        let failed = json!({
            "type": "response_item",
            "timestamp": ts,
            "payload": {
                "type": "image_generation_call",
                "id": "ig_2",
                "status": "failed"
            }
        });
        f.line(failed.to_string().as_bytes(), owner, source, &mut seen, &mut order);
        // Event with count=2
        let evt = json!({
            "type": "event_msg",
            "timestamp": ts,
            "payload": {
                "type": "image_generation_end",
                "id": "ig_3",
                "status": "completed",
                "image_count": 2
            }
        });
        f.line(evt.to_string().as_bytes(), owner, source, &mut seen, &mut order);
        assert_eq!(f.images_lifetime, 3);
        let mut totals = Totals::default();
        totals.add_images(f.images_lifetime);
        let mut cfg = PricingConfig::default();
        assert!((totals.effective_cost(&cfg).0 - 3.0 * 0.0529).abs() < 1e-12);
        cfg.set_image_rate(0.10);
        assert!((totals.effective_cost(&cfg).0 - 0.30).abs() < 1e-12);
    }
    #[test]
    fn incremental_lines_hold_partials_and_ignore_bad_lines_and_owner_is_filename() {
        let mut f = FileState {
            model: "gpt-6-luna".into(),
            ..FileState::default()
        };
        let line=br#"{"type":"token_usage_record","payload":{"thread_id":"01a28b60-8a0c-7a90-ac16-a2beeaa66fce","response_id":"r1","model":"gpt-6-luna","usage":{"input_tokens":100,"cached_input_tokens":20,"output_tokens":5,"total_tokens":105},"thread_token_usage":{"input_tokens":100,"cached_input_tokens":20,"output_tokens":5,"total_tokens":105}}}"#;
        let owner = "01a28b60-8a0c-7a90-ac16-a2beeaa66fce";
        let source =
            Path::new("rollout-2026-12-19T01-58-09-01a28b60-8a0c-7a90-ac16-a2beeaa66fce.jsonl");
        let mut seen = HashMap::new();
        let mut order = VecDeque::new();
        f.append(&line[..35], owner, source, &mut seen, &mut order);
        assert_eq!(f.records.lifetime.requests, 0);
        f.append(&line[35..], owner, source, &mut seen, &mut order);
        assert_eq!(f.records.lifetime.requests, 0);
        f.append(b"\nnot json\n", owner, source, &mut seen, &mut order);
        assert_eq!(f.records.lifetime.requests, 1);
        assert_eq!(f.errors, 1);
        assert_eq!(
            owner_id(Path::new(
                "rollout-2026-12-19T01-58-09-01a28b60-8a0c-7a90-ac16-a2beeaa66fce.jsonl"
            ))
            .unwrap(),
            "01a28b60-8a0c-7a90-ac16-a2beeaa66fce"
        );
    }

    #[test]
    fn file_offsets_increment_and_duplicate_response_is_counted_once() {
        let owner = "01a28b60-8a0c-7a90-ac16-a2beeaa66fce";
        let base = std::env::temp_dir().join(format!(
            "hud-{}-{}.jsonl",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let duplicate = base.with_file_name(format!(
            "{}-copy.jsonl",
            base.file_stem().unwrap().to_string_lossy()
        ));
        let record = format!(
            "{{\"type\":\"token_usage_record\",\"payload\":{{\"thread_id\":\"{owner}\",\"response_id\":\"dedup-1\",\"model\":\"gpt-6-luna\",\"usage\":{{\"input_tokens\":10,\"cached_input_tokens\":0,\"output_tokens\":1,\"total_tokens\":11}}}}}}"
        );
        let source_a = base.clone();
        let source_b = duplicate.clone();
        let mut states = [FileState::default(), FileState::default()];
        let mut seen = HashMap::new();
        let mut order = VecDeque::new();
        for (i, path) in [&base, &duplicate].into_iter().enumerate() {
            let initial = if i == 0 {
                &record[..20]
            } else {
                record.as_str()
            };
            fs::write(path, initial).unwrap();
            let mut data = Vec::new();
            let mut file = File::open(path).unwrap();
            file.seek(SeekFrom::Start(states[i].offset)).unwrap();
            file.read_to_end(&mut data).unwrap();
            states[i].offset += data.len() as u64;
            states[i].append(&data, owner, path, &mut seen, &mut order);
        }
        fs::OpenOptions::new()
            .append(true)
            .open(&base)
            .unwrap()
            .write_all(format!("{}\n", &record[20..]).as_bytes())
            .unwrap();
        let mut data = Vec::new();
        let mut file = File::open(&base).unwrap();
        file.seek(SeekFrom::Start(states[0].offset)).unwrap();
        file.read_to_end(&mut data).unwrap();
        states[0].offset += data.len() as u64;
        states[0].append(&data, owner, &source_a, &mut seen, &mut order);
        states[1].append(b"\n", owner, &source_b, &mut seen, &mut order);
        assert_eq!(states[0].records.lifetime.requests, 1);
        assert_eq!(states[1].records.lifetime.requests, 0);
        let _ = fs::remove_file(base);
        let _ = fs::remove_file(duplicate);
    }
}
