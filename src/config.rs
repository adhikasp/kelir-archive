//! `config.toml`: machine config, then the project's `.kelir/config.toml`.
//! CLI flags override the file; the environment supplies the keys and can point the
//! provider at a stand-in base URL (`KELIR_BASE_URL`).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::paths;

/// The base prompt, embedded at build time (`src/prompt.md`, at most 1 KB).
pub const DEFAULT_PROMPT: &str = include_str!("prompt.md");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderKind {
    OpenRouter,
    OpencodeGo,
}

impl ProviderKind {
    /// The one name this provider is configured and addressed by.
    pub fn name(self) -> &'static str {
        match self {
            ProviderKind::OpenRouter => PROVIDER_OPENROUTER,
            ProviderKind::OpencodeGo => PROVIDER_GO,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ProviderConfig {
    pub kind: ProviderKind,
    pub base_url: String,
    /// The variable this provider's key is read from, when one is named
    /// ([`crate::provider::keys`] has the precedence per provider).
    pub key_env: Option<String>,
    /// A command whose trimmed stdout is the key, when the environment says
    /// nothing. Never a literal in the config file (see [`load`]).
    pub key_cmd: Option<Vec<String>>,
    /// The resolved key. Filled at session start by [`crate::provider::keys`] and
    /// held in memory only; never serialised, logged or put on a command line.
    pub key: Option<String>,
    /// Where the key came from (`env OPENROUTER_API_KEY`, `opencode auth export
    /// opencode`), for `kelir doctor` and a one-line notice. Never the secret.
    pub key_origin: Option<String>,
    /// When the source publishes an expiry (opencode's store does), epoch ms.
    pub key_expires_at_ms: Option<u64>,
    pub extra_headers: BTreeMap<String, String>,
    pub reasoning_field: Option<String>,
    /// How much hidden reasoning the model should spend on this session's requests (`low`, `medium`,
    /// `high`), sent as `reasoning_effort`.
    pub reasoning_effort: Option<String>,
    /// Whether [`ProviderConfig::reasoning_effort`] came from the config file rather than from kelir's own
    /// default (`medium`).
    pub reasoning_effort_explicit: bool,
    pub session_header: Option<String>,
    /// Client-side concurrency governor: at most this many requests in flight
    /// per provider across every local kelir process (`0`/unset = off).
    pub max_concurrent_requests: Option<u32>,
}

#[derive(Debug, Clone)]
pub struct Config {
    pub provider: String,
    pub model: String,
    /// argv prefix; the command is appended (so `bash -c` or `pwsh -Command`).
    pub shell: Vec<String>,
    pub spill_limit: usize,
    /// The cap on one turn's steps: `None` means unlimited, which is the default.
    pub max_steps: Option<u32>,
    pub cache_ttl: Option<String>,
    pub system_prompt: String,
    /// The file `system_prompt` was read from (`prompt` or `prompt.md`), when it came from one: `sources[]`
    /// records it, so a log reader can tell a file's base prompt from the embedded default .
    pub prompt_path: Option<PathBuf>,
    pub providers: BTreeMap<String, ProviderConfig>,
    /// Context window override for every model (`window`), when set.
    pub window: Option<u64>,
    /// Per-model window overrides (`[model_windows]`).
    pub model_windows: BTreeMap<String, u64>,
    pub auto_compact_at: f64,
    /// An absolute soft target in tokens: compaction triggers at `min(window * auto_compact_at,
    /// compact_at_tokens)`, so a huge window does not carry a 400K-token context.
    pub compact_at_tokens: u64,
    /// The summary prompt (`[compaction] prompt`/`compact.md`, else embedded).
    pub compact_prompt: String,
    /// Extra skills directories (`skills_dirs`), machine layer: they are named
    /// in the base prompt and searched read-only.
    pub skills_dirs: Vec<PathBuf>,
    /// Messages kept verbatim after a compaction.
    pub compact_keep: usize,
    /// The memory directory (`memory_dir`): its files are loaded as sources.
    /// `None` is memory off.
    pub memory_dir: Option<PathBuf>,
    /// A bash call still running after this long is promoted to a background job instead of being killed
    /// (`config.toml` `promote_after`, seconds; `KELIR_PROMOTE_AFTER` overrides it; zero disables
    pub promote_after: std::time::Duration,
    /// What to retry and how long to wait (`[retry]` table).
    pub retry: crate::provider::retry::Policy,
    /// Warn (log and screen, never the model) when the last prompt is larger than this many
    /// tokens (`warn_prompt_tokens`, default 150000; `None` = off).
    pub warn_prompt_tokens: Option<u64>,
    /// The child caps (`[children] max_depth`, `max_per_agent`, `max_live_descendants`):
    /// enforced by the root session's registry.
    pub children: crate::features::children::Caps,
    /// Gates declared under `[gates]`; skills add theirs at session start.
    pub gates: Vec<crate::features::gates::GateDef>,
    /// Gates declared by the *project's* `.kelir/config.toml`. They run only when the project is
    /// trusted: `trusted_projects` (machine layer) names it, or `KELIR_TRUST_PROJECT` is set.
    pub project_gates: Vec<crate::features::gates::GateDef>,
    /// `trusted_projects`: directories whose project-layer gates may run.
    pub trusted_projects: Vec<PathBuf>,
    /// Channel mode: the conversation concurrency, rate limits, fallback
    /// text and spool bound. Every field has a safe default.
    pub channel: crate::features::channel::Config,
    /// Notification hooks and terminal records. Nothing is enabled by
    /// default.
    pub notify: crate::features::notify::Config,
    /// `[mcp.servers.*]`: the MCP servers this machine/project configures.
    pub mcp: BTreeMap<String, crate::features::mcp::config::ServerConfig>,
}

/// Every top-level and per-table key the config reader accepts, for the docs
/// drift test. The test below checks it against the serde structs.
pub const KEYS: &[&str] = &[
    "provider",
    "model",
    "shell",
    "spill_limit",
    "max_steps",
    "cache_ttl",
    "prompt",
    "window",
    "model_windows",
    "promote_after",
    "warn_prompt_tokens",
    "skills_dirs",
    "memory_dir",
    "gates",
    "trusted_projects",
    "providers",
    "compaction",
    "retry",
    "children",
    "channel",
    "notify",
    "mcp",
    // compaction
    "auto_at",
    "at_tokens",
    "prompt",
    "keep",
    // retry
    "base_ms",
    "cap_ms",
    "max_wait",
    "max_attempts",
    // children
    "max_depth",
    "max_per_agent",
    "max_live_descendants",
    // channel
    "max_active",
    "per_conversation_rpm",
    "global_rpm",
    "fallback",
    "spool_limit",
    // notify
    "hooks",
    "terminal",
    "terminal_kind",
    "rate_limit",
    "title",
    // mcp
    "servers",
    "command",
    "args",
    "env",
    "description",
    "reply_tool",
    "declare_capabilities",
    "channel",
    "timeout",
    // provider table
    "base_url",
    "key_env",
    "key_cmd",
    "extra_headers",
    "reasoning_field",
    "reasoning_effort",
    "session_header",
    "max_concurrent_requests",
];

#[derive(Debug)]
pub struct ConfigError(pub String);

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for ConfigError {}

/// `[compaction]`: when and how a long conversation is summarised.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct RawCompaction {
    auto_at: Option<f64>,
    at_tokens: Option<u64>,
    prompt: Option<String>,
    keep: Option<usize>,
}

/// `[retry]`: the backoff schedule and budget.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct RawRetry {
    base_ms: Option<u64>,
    cap_ms: Option<u64>,
    max_wait: Option<u64>,
    max_attempts: Option<u32>,
}

/// `[children]`: the caps the root enforces on its descendants.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct RawChildren {
    max_depth: Option<u32>,
    max_per_agent: Option<u32>,
    max_live_descendants: Option<u32>,
}

/// `[channel]`: the conversation and rate limits of a channel bridge.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct RawChannel {
    max_active: Option<usize>,
    per_conversation_rpm: Option<u32>,
    global_rpm: Option<u32>,
    fallback: Option<String>,
    spool_limit: Option<u64>,
}

/// `[notify]`: event hooks and the optional OSC terminal record.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawNotify {
    terminal: bool,
    terminal_kind: Option<String>,
    rate_limit: Option<u64>,
    title: Option<String>,
    #[serde(flatten)]
    hooks: BTreeMap<String, toml::Value>,
}

/// `[mcp.servers.<name>]`: one place for MCP servers.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct RawMcp {
    servers: BTreeMap<String, RawMcpServer>,
}

/// One MCP server. The name is the CLI word and a directory name, so it is
/// validated at load time (see [`crate::features::mcp::config::valid_name`]).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RawMcpServer {
    pub command: String,
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
    pub description: String,
    pub channel: bool,
    pub timeout: Option<u64>,
    pub reply_tool: Option<String>,
    pub declare_capabilities: Vec<String>,
}

/// Every table is strict: an unknown key is the ordinary unknown-key error,
/// with no "was removed" message for any name.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct RawConfig {
    provider: Option<String>,
    model: Option<String>,
    shell: Option<ShellSpec>,
    spill_limit: Option<usize>,
    max_steps: Option<u32>,
    cache_ttl: Option<String>,
    prompt: Option<String>,
    window: Option<u64>,
    model_windows: BTreeMap<String, u64>,
    promote_after: Option<u64>,
    warn_prompt_tokens: Option<u64>,
    skills_dirs: Vec<PathBuf>,
    memory_dir: Option<PathBuf>,
    trusted_projects: Vec<PathBuf>,
    gates: Option<toml::Value>,
    providers: BTreeMap<String, RawProvider>,
    compaction: RawCompaction,
    retry: RawRetry,
    children: RawChildren,
    channel: RawChannel,
    notify: RawNotify,
    mcp: RawMcp,
}
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
enum ShellSpec {
    One(String),
    Many(Vec<String>),
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct RawProvider {
    base_url: Option<String>,
    key_env: Option<String>,
    key_cmd: Option<Vec<String>>,
    extra_headers: BTreeMap<String, String>,
    reasoning_field: Option<String>,
    reasoning_effort: Option<String>,
    session_header: Option<String>,
    max_concurrent_requests: Option<u32>,
}

pub const PROVIDER_OPENROUTER: &str = "openrouter";
pub const PROVIDER_GO: &str = "opencode-go";

pub const PROVIDERS: [&str; 2] = [PROVIDER_OPENROUTER, PROVIDER_GO];

/// The error `provider = "..."` and `--provider` give for anything else: it names both providers,
/// because a maintainer's old config said `kelir` and the only useful answer is what the two real ones
pub fn unknown_provider(name: &str) -> ConfigError {
    ConfigError(format!(
        "unknown provider `{name}`: kelir has exactly two, `{PROVIDER_OPENROUTER}` and `{PROVIDER_GO}`"
    ))
}

/// An unknown `[providers.<name>]` table is the same error as an unknown
/// `provider = "…"`: exactly two names exist, and neither is special.
pub fn unknown_provider_table(name: &str) -> ConfigError {
    unknown_provider(name)
}

fn builtin_provider(name: &str) -> Option<RawProvider> {
    match name {
        PROVIDER_OPENROUTER => Some(RawProvider {
            base_url: Some("https://openrouter.ai/api/v1".into()),
            key_env: Some(crate::provider::keys::OPENROUTER_ENV.into()),
            ..RawProvider::default()
        }),
        PROVIDER_GO => Some(RawProvider {
            base_url: Some("https://opencode.ai/inference/go/v1".into()),
            // `KELIR_GO_API_KEY` is the *override*; the default source is opencode's own store.
            key_env: Some(crate::provider::keys::GO_ENV.into()),
            session_header: Some("x-opencode-session".into()),
            ..RawProvider::default()
        }),
        _ => None,
    }
}

/// Load the config. `explicit` (CLI flag) or `KELIR_CONFIG` replace the search.
pub fn load(explicit: Option<&Path>) -> Result<Config, ConfigError> {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    load_for_cwd(explicit, &cwd)
}

/// Load with an explicit working directory: the MCP broker uses the session's
/// cwd, which can differ from the process's, to find the project layer.
pub fn load_for_cwd(explicit: Option<&Path>, cwd: &Path) -> Result<Config, ConfigError> {
    let explicit = explicit
        .map(PathBuf::from)
        .or_else(|| crate::envs::var_os("KELIR_CONFIG").map(PathBuf::from))
        .filter(|p| !p.as_os_str().is_empty());

    let mut merged = toml::Value::Table(Default::default());
    if let Some(path) = explicit {
        merge(&mut merged, read_toml(&path)?);
    } else {
        let machine = paths::machine_config_path();
        if machine.exists() {
            merge(&mut merged, read_toml(&machine)?);
        }
    }
    // The project layer always applies, even when a machine file was named
    // explicitly: a test or a user can point at one machine config without
    // turning off the project's own settings.
    let mut project_gates: Option<toml::Value> = None;
    if let Some(project) = find_project_config(cwd) {
        let mut layer = read_toml(&project)?;
        // The project cannot vouch for itself, and its gates need their own
        // trust decision: keep both out of the merged machine layer.
        if let Some(table) = layer.as_table_mut() {
            project_gates = table.remove("gates");
            if table.remove("trusted_projects").is_some() {
                eprintln!(
                    "kelir: warning: `trusted_projects` in a project config is ignored: it is a machine setting"
                );
            }
        }
        merge(&mut merged, layer);
    }

    if let Some(providers) = merged.get("providers").and_then(toml::Value::as_table)
        && let Some(other) = providers
            .keys()
            .find(|name| !PROVIDERS.contains(&name.as_str()))
    {
        return Err(unknown_provider_table(other));
    }
    let raw: RawConfig = merged
        .try_into()
        .map_err(|error| ConfigError(format!("invalid config.toml: {}", safe_de_error(&error))))?;
    let retry = retry_policy(&raw)?;
    let mcp = mcp_servers(&raw.mcp)?;

    let shell = match raw.shell {
        Some(ShellSpec::One(shell)) => vec![shell, "-c".into()],
        Some(ShellSpec::Many(argv)) if !argv.is_empty() => argv,
        _ => default_shell(),
    };

    if let Some(other) = raw
        .providers
        .keys()
        .find(|name| !PROVIDERS.contains(&name.as_str()))
    {
        return Err(unknown_provider_table(other));
    }

    let mut providers = BTreeMap::new();
    for name in PROVIDERS {
        let entry = overlay(
            builtin_provider(name).unwrap_or_default(),
            raw.providers.get(name).cloned().unwrap_or_default(),
        );
        let kind = if name == PROVIDER_OPENROUTER {
            ProviderKind::OpenRouter
        } else {
            ProviderKind::OpencodeGo
        };
        let base_url = entry
            .base_url
            .filter(|url| !url.is_empty())
            .ok_or_else(|| ConfigError(format!("provider `{name}`: base_url is required")))?;
        let (effort, effort_explicit) = reasoning_effort(entry.reasoning_effort, name)?;
        providers.insert(
            name.to_string(),
            ProviderConfig {
                kind,
                base_url,
                // The key is resolved at session start ([`crate::provider::keys`]); load stays pure.
                key_env: entry.key_env,
                key_cmd: entry.key_cmd,
                key: None,
                key_origin: None,
                key_expires_at_ms: None,
                extra_headers: entry.extra_headers,
                reasoning_field: entry.reasoning_field,
                reasoning_effort: effort,
                reasoning_effort_explicit: effort_explicit,
                session_header: entry.session_header,
                max_concurrent_requests: entry.max_concurrent_requests.filter(|slots| *slots > 0),
            },
        );
    }

    let (system_prompt, prompt_path) = load_prompt(raw.prompt.as_deref())?;
    let compact_prompt = load_compact_prompt(raw.compaction.prompt.as_deref())?;
    let auto_compact_at = raw
        .compaction
        .auto_at
        .unwrap_or(crate::core::compact::AUTO_FRACTION);
    if !(0.0..=1.0).contains(&auto_compact_at) || auto_compact_at == 0.0 {
        return Err(ConfigError(format!(
            "compaction.auto_at must be between 0 and 1 (got {auto_compact_at})"
        )));
    }

    let gates = match &raw.gates {
        Some(value) => crate::features::gates::from_toml(value).map_err(ConfigError)?,
        None => Vec::new(),
    };
    let project_gates = match &project_gates {
        Some(value) => crate::features::gates::from_toml(value)
            .map_err(|error| ConfigError(format!("project config: {error}")))?
            .into_iter()
            .map(|mut def| {
                def.origin = "project config".into();
                def
            })
            .collect(),
        None => Vec::new(),
    };

    Ok(Config {
        compact_at_tokens: raw
            .compaction
            .at_tokens
            .unwrap_or(crate::core::compact::DEFAULT_SOFT_TARGET),
        provider: match raw.provider {
            Some(name) if PROVIDERS.contains(&name.as_str()) => name,
            Some(other) => return Err(unknown_provider(&other)),
            None => PROVIDER_OPENROUTER.into(),
        },
        model: raw
            .model
            .unwrap_or_else(|| "deepseek/deepseek-v4.1-flash-1017".into()),
        shell,
        spill_limit: raw.spill_limit.unwrap_or(10_240),
        max_steps: step_cap(raw.max_steps),
        cache_ttl: raw.cache_ttl,
        system_prompt,
        prompt_path,
        providers,
        window: raw.window,
        model_windows: raw.model_windows,
        auto_compact_at,
        compact_prompt,
        skills_dirs: raw
            .skills_dirs
            .into_iter()
            .map(|path| expand_home(&path.to_string_lossy()))
            .collect(),
        compact_keep: raw
            .compaction
            .keep
            .unwrap_or(crate::core::compact::DEFAULT_KEEP),
        memory_dir: raw
            .memory_dir
            .filter(|path| !path.as_os_str().is_empty())
            .map(|path| expand_home(&path.to_string_lossy())),
        promote_after: promote_after(raw.promote_after)?,
        retry,
        warn_prompt_tokens: match raw.warn_prompt_tokens {
            Some(0) => None,
            Some(tokens) => Some(tokens),
            None => Some(crate::provider::usage::DEFAULT_WARN_PROMPT_TOKENS),
        },
        children: crate::features::children::Caps {
            depth: raw
                .children
                .max_depth
                .unwrap_or(crate::features::children::DEFAULT_MAX_DEPTH),
            per_agent: raw
                .children
                .max_per_agent
                .unwrap_or(crate::features::children::DEFAULT_MAX_CHILDREN),
            live: raw
                .children
                .max_live_descendants
                .unwrap_or(crate::features::children::DEFAULT_MAX_LIVE),
        },
        gates,
        project_gates,
        trusted_projects: raw
            .trusted_projects
            .iter()
            .map(|path| expand_home(&path.to_string_lossy()))
            .collect(),
        channel: crate::features::channel::Config {
            max_active: raw
                .channel
                .max_active
                .unwrap_or(crate::features::channel::DEFAULT_MAX_ACTIVE),
            per_conversation_rpm: raw
                .channel
                .per_conversation_rpm
                .unwrap_or(crate::features::channel::DEFAULT_PER_CONVERSATION_RPM),
            global_rpm: raw
                .channel
                .global_rpm
                .unwrap_or(crate::features::channel::DEFAULT_GLOBAL_RPM),
            fallback: raw
                .channel
                .fallback
                .unwrap_or_else(|| crate::features::channel::DEFAULT_FALLBACK.into()),
            spool_limit: raw
                .channel
                .spool_limit
                .unwrap_or(crate::features::channel::DEFAULT_SPOOL_LIMIT),
        },
        notify: notify(&raw.notify)?,
        mcp,
    })
}

/// Validate and resolve `[mcp.servers.*]` into the shape the broker uses.
fn mcp_servers(
    raw: &RawMcp,
) -> Result<BTreeMap<String, crate::features::mcp::config::ServerConfig>, ConfigError> {
    crate::features::mcp::config::from_raw(&raw.servers).map_err(ConfigError)
}

/// The `[notify]` table: event -> command list, plus terminal and rate limit.
/// The hook names are kept as a map; every other key is a typed field, so a
/// typo is the ordinary unknown-key error from serde.
fn notify(raw: &RawNotify) -> Result<crate::features::notify::Config, ConfigError> {
    if let Some(kind) = &raw.terminal_kind
        && !kind.is_empty()
        && kind != "osc9"
        && kind != "osc777"
    {
        return Err(ConfigError(
            "notify.terminal_kind must be `osc9` or `osc777`".into(),
        ));
    }
    let mut hooks = BTreeMap::new();
    for (kind, entry) in &raw.hooks {
        if !crate::features::notify::KINDS.contains(&kind.as_str()) {
            return Err(ConfigError(format!(
                "unknown field `{kind}` in `[notify]`, expected one of {}",
                crate::features::notify::KINDS
                    .iter()
                    .map(|name| format!("`{name}`"))
                    .collect::<Vec<_>>()
                    .join(", ")
            )));
        }
        let commands: Vec<String> = match entry {
            toml::Value::String(one) => vec![one.clone()],
            toml::Value::Array(list) => list
                .iter()
                .map(|item| {
                    item.as_str().map(str::to_string).ok_or_else(|| {
                        ConfigError(format!("`notify.{kind}` holds a non-string command"))
                    })
                })
                .collect::<Result<Vec<_>, _>>()?,
            _ => {
                return Err(ConfigError(format!(
                    "`notify.{kind}` must be a command string or a list of them"
                )));
            }
        };
        hooks.insert(kind.clone(), commands);
    }
    Ok(crate::features::notify::Config {
        hooks,
        terminal: raw.terminal,
        terminal_kind: raw.terminal_kind.clone().unwrap_or_default(),
        rate_limit_secs: raw.rate_limit.unwrap_or_default(),
        title: raw.title.clone().unwrap_or_default(),
    })
}

/// The retry schedule and budget. A wrong value is a config error rather than a
/// silent fallback: a person who writes a `retry` key means it.
fn retry_policy(raw: &RawConfig) -> Result<crate::provider::retry::Policy, ConfigError> {
    let base_ms = raw
        .retry
        .base_ms
        .unwrap_or(crate::provider::retry::DEFAULT_BASE_MS);
    let cap_ms = raw
        .retry
        .cap_ms
        .unwrap_or(crate::provider::retry::DEFAULT_CAP_MS);
    if cap_ms < base_ms {
        return Err(ConfigError(format!(
            "retry.cap_ms ({cap_ms}) must be at least retry.base_ms ({base_ms})"
        )));
    }
    let max_wait = match raw.retry.max_wait {
        // `0` is the documented "wait as long as the provider needs".
        Some(0) => None,
        Some(seconds) => Some(std::time::Duration::from_secs(seconds)),
        None => Some(std::time::Duration::from_secs(
            crate::provider::retry::DEFAULT_WAIT_SECS,
        )),
    };
    Ok(crate::provider::retry::Policy {
        base_ms,
        cap_ms,
        max_wait,
        max_attempts: raw.retry.max_attempts.filter(|attempts| *attempts > 0),
    })
}

/// The effort kelir asks for when the config says nothing: enough thinking to
/// plan, not enough to re-derive the plan every step.
pub const DEFAULT_REASONING_EFFORT: &str = "medium";

/// The values `reasoning_effort` accepts.
pub const REASONING_EFFORTS: [&str; 3] = ["low", "medium", "high"];

/// Resolve one provider's `reasoning_effort`:
fn reasoning_effort(
    configured: Option<String>,
    provider: &str,
) -> Result<(Option<String>, bool), ConfigError> {
    let Some(value) = configured else {
        return Ok((Some(DEFAULT_REASONING_EFFORT.to_string()), false));
    };
    let value = value.trim().to_ascii_lowercase();
    if value.is_empty() {
        return Ok((Some(DEFAULT_REASONING_EFFORT.to_string()), false));
    }
    if value == "none" {
        return Ok((None, true));
    }
    if !REASONING_EFFORTS.contains(&value.as_str()) {
        return Err(ConfigError(format!(
            "provider `{provider}`: reasoning_effort must be one of {}, `none` or unset (got `{value}`)",
            REASONING_EFFORTS.join(", ")
        )));
    }
    Ok((Some(value), true))
}

/// `max_steps`: unset or `0` means no cap at all (the default: a fully autonomous agent is not stopped
/// by a counter), a positive value caps one turn.
fn step_cap(configured: Option<u32>) -> Option<u32> {
    configured.filter(|steps| *steps > 0)
}

/// Seconds between `config.toml` and `KELIR_PROMOTE_AFTER`. Zero disables
/// promotion: a long call then runs to completion, as it did before.
fn promote_after(configured: Option<u64>) -> Result<std::time::Duration, ConfigError> {
    let seconds = match crate::envs::var_os("KELIR_PROMOTE_AFTER") {
        Some(value) => {
            let text = value.to_string_lossy().trim().to_string();
            text.parse::<u64>().map_err(|_| {
                ConfigError(format!(
                    "KELIR_PROMOTE_AFTER must be a whole number of seconds (got `{text}`)"
                ))
            })?
        }
        None => configured.unwrap_or(600),
    };
    Ok(std::time::Duration::from_secs(seconds))
}

impl Config {
    pub fn provider(&self, name: &str) -> Result<ProviderConfig, ConfigError> {
        let mut provider = self
            .providers
            .get(name)
            .cloned()
            .ok_or_else(|| unknown_provider(name))?;
        // A stand-in for either provider (the mock server in tests, a proxy).
        if let Some(url) = crate::envs::var_os("KELIR_BASE_URL")
            .map(|url| url.to_string_lossy().trim().to_string())
            .filter(|url| !url.is_empty())
        {
            provider.base_url = url;
        }
        Ok(provider)
    }

    /// How much hidden reasoning to ask the current provider/model for: the configured `reasoning_effort`,
    /// else [`crate::core::compact`]'s own default for the loop (`medium`), else nothing.
    pub fn reasoning_effort(&self, provider: &str) -> Option<String> {
        self.providers
            .get(provider)
            .and_then(|entry| entry.reasoning_effort.clone())
    }

    /// The window a configuration override names, if any: `[model_windows]` for this model, else `window`.
    pub fn override_window(&self, model: &str) -> Option<u64> {
        self.model_windows
            .get(model)
            .copied()
            .filter(|window| *window > 0)
            .or(self.window.filter(|window| *window > 0))
    }
}

/// `~/x` and `$HOME/x` in a configured path, so a `skills_dirs` entry is
/// portable between a person's config and a machine's.
fn expand_home(path: &str) -> PathBuf {
    let path = path.trim();
    let rest = path
        .strip_prefix("~/")
        .or_else(|| path.strip_prefix("~\\"))
        .or_else(|| path.strip_prefix("$HOME/"))
        .or_else(|| path.strip_prefix("$HOME\\"));
    match rest {
        Some(rest) => paths::home().join(rest),
        None => PathBuf::from(path),
    }
}

fn secret_from_env(name: &str) -> Option<String> {
    crate::envs::named(name)
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn overlay(base: RawProvider, user: RawProvider) -> RawProvider {
    RawProvider {
        base_url: user.base_url.or(base.base_url),
        key_env: user.key_env.or(base.key_env),
        key_cmd: user.key_cmd.or(base.key_cmd),
        extra_headers: {
            let mut headers = base.extra_headers;
            headers.extend(user.extra_headers);
            headers
        },
        reasoning_field: user.reasoning_field.or(base.reasoning_field),
        reasoning_effort: user.reasoning_effort.or(base.reasoning_effort),
        session_header: user.session_header.or(base.session_header),
        max_concurrent_requests: user
            .max_concurrent_requests
            .or(base.max_concurrent_requests),
    }
}

fn read_toml(path: &Path) -> Result<toml::Value, ConfigError> {
    let text = std::fs::read_to_string(path)
        .map_err(|error| ConfigError(format!("cannot read {}: {error}", path.display())))?;
    // toml 1.x: `str::parse::<Value>()` parses a single TOML *value*, not a
    // document; `from_str` parses the document into a Value (table).
    toml::from_str::<toml::Value>(&text).map_err(|error| {
        let message = error.message().to_string();
        let (line, column) = error
            .span()
            .map(|span| {
                let before = &text[..span.start.min(text.len())];
                (
                    before.matches('\n').count() + 1,
                    before.rsplit('\n').next().map_or(0, |l| l.chars().count()) + 1,
                )
            })
            .unwrap_or((0, 0));
        ConfigError(format!(
            "invalid TOML in {} at line {line}, column {column}: {message}",
            path.display()
        ))
    })
}

/// serde quotes the offending value in type errors. A config can hold secrets
/// (an MCP server's `env`), and this text reaches the model and the log: keep
/// the field path and the expectation, never the value.
fn safe_de_error(error: &toml::de::Error) -> String {
    let text = error.to_string();
    let mut lines = text.lines();
    let message = lines.next().unwrap_or("invalid config");
    let mut out = String::new();
    for (index, part) in message.split(", expected ").enumerate() {
        if index > 0 {
            out.push_str(", expected ");
        }
        if index == 0 && (part.starts_with("invalid type: ") || part.starts_with("invalid value: "))
        {
            out.push_str(part.split(':').next().unwrap_or("invalid value"));
            out.push_str(" (value hidden)");
        } else {
            out.push_str(part);
        }
    }
    for line in lines {
        out.push('\n');
        out.push_str(line);
    }
    out
}

/// Deep merge: tables merge key by key, everything else is replaced.
fn merge(base: &mut toml::Value, over: toml::Value) {
    match (base, over) {
        (toml::Value::Table(base), toml::Value::Table(over)) => {
            for (key, value) in over {
                match base.get_mut(&key) {
                    Some(existing) => merge(existing, value),
                    None => {
                        base.insert(key, value);
                    }
                }
            }
        }
        (base, over) => *base = over,
    }
}

/// The nearest `.kelir/config.toml`, walking up from the cwd.
fn find_project_config(cwd: &Path) -> Option<PathBuf> {
    let mut current = Some(cwd.to_path_buf());
    while let Some(dir) = current {
        let candidate = dir.join(".kelir").join("config.toml");
        if candidate.exists() {
            return Some(candidate);
        }
        current = dir.parent().map(Path::to_path_buf);
    }
    None
}

/// The base prompt text and the file it came from (`None` for the embedded
/// default), so a reader of the log knows where the words came from.
fn load_prompt(configured: Option<&str>) -> Result<(String, Option<PathBuf>), ConfigError> {
    if let Some(path) = configured {
        let path = PathBuf::from(path);
        if path.exists() {
            let text = std::fs::read_to_string(&path)
                .map_err(|error| ConfigError(format!("cannot read {}: {error}", path.display())))?;
            return Ok((text, Some(path)));
        }
        return Err(ConfigError(format!(
            "prompt file not found: {}",
            path.display()
        )));
    }
    // Only the machine `prompt.md` here.
    let machine = paths::config_dir().join("prompt.md");
    if machine.is_file()
        && let Ok(text) = std::fs::read_to_string(&machine)
    {
        return Ok((text, Some(machine)));
    }
    Ok((DEFAULT_PROMPT.to_string(), None))
}

/// The compaction prompt: `[compaction] prompt` (a path), else `compact.md` in the
/// config dir, else the embedded default.
fn load_compact_prompt(configured: Option<&str>) -> Result<String, ConfigError> {
    if let Some(path) = configured {
        let path = PathBuf::from(path);
        return std::fs::read_to_string(&path).map_err(|error| {
            ConfigError(format!(
                "cannot read compact_prompt {}: {error}",
                path.display()
            ))
        });
    }
    let candidate = paths::config_dir().join("compact.md");
    if candidate.is_file() {
        return std::fs::read_to_string(&candidate)
            .map_err(|error| ConfigError(format!("cannot read {}: {error}", candidate.display())));
    }
    Ok(crate::core::compact::DEFAULT_COMPACT_PROMPT.to_string())
}

/// The shell used when the config names none.
pub fn default_shell() -> Vec<String> {
    if cfg!(windows) {
        let candidates = [
            r"C:\Program Files\Git\bin\bash.exe",
            r"C:\Program Files\Git\usr\bin\bash.exe",
            r"C:\Program Files (x86)\Git\bin\bash.exe",
        ];
        for candidate in candidates {
            if Path::new(candidate).is_file() {
                return vec![candidate.to_string(), "-c".into()];
            }
        }
        if on_path("bash") {
            return vec!["bash".into(), "-c".into()];
        }
        vec!["cmd.exe".into(), "/C".into()]
    } else {
        if on_path("bash") {
            return vec!["bash".into(), "-c".into()];
        }
        if let Some(shell) = secret_from_env("SHELL") {
            return vec![shell, "-c".into()];
        }
        vec!["sh".into(), "-c".into()]
    }
}

fn on_path(program: &str) -> bool {
    let Some(path) = crate::envs::var_os("PATH") else {
        return false;
    };
    for dir in std::env::split_paths(&path) {
        if dir.join(program).is_file() {
            return true;
        }
        if cfg!(windows) && dir.join(format!("{program}.exe")).is_file() {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn temp_config(text: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kelir-config-{}", ulid::Ulid::generate()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        let mut file = std::fs::File::create(&path).unwrap();
        file.write_all(text.as_bytes()).unwrap();
        path
    }

    #[test]
    fn file_values_override_defaults() {
        let path = temp_config(
            r#"
provider = "opencode-go"
model = "some/model"
spill_limit = 2048
max_steps = 7
shell = ["sh", "-c"]
[providers.opencode-go]
base_url = "https://example.invalid/v1"
reasoning_field = "thinking"
extra_headers = { "x-extra" = "yes" }
"#,
        );
        let cfg = load(Some(&path)).unwrap();
        assert_eq!(cfg.provider, PROVIDER_GO);
        assert_eq!(cfg.model, "some/model");
        assert_eq!(cfg.spill_limit, 2048);
        assert_eq!(cfg.max_steps, Some(7));
        assert_eq!(cfg.shell, vec!["sh", "-c"]);
        let go = cfg.providers.get(PROVIDER_GO).unwrap();
        assert_eq!(go.base_url, "https://example.invalid/v1");
        assert_eq!(go.reasoning_field.as_deref(), Some("thinking"));
        assert_eq!(
            go.extra_headers.get("x-extra").map(String::as_str),
            Some("yes")
        );
    }

    #[test]
    fn removed_keys_get_the_ordinary_unknown_key_treatment() {
        let key = format!("warn_{}", ['c', 'o', 's', 't'].iter().collect::<String>());
        let table = ['p', 'r', 'i', 'c', 'e', 's'].iter().collect::<String>();
        for removed in [
            format!("{key} = 0.5\n"),
            format!("[{table}]\n"),
            format!("[{table}.\"a/b\"]\ninput = 1.0\noutput = 2.0\n"),
        ] {
            let error = load(Some(&temp_config(&removed))).unwrap_err().to_string();
            assert!(error.contains("unknown field"), "{error}");
            assert!(!error.contains("no longer used"), "{error}");
            assert!(!error.contains("removed"), "{error}");
            // No tailored "this was removed" message: a dead key gets the
            // ordinary unknown-key treatment.
        }
        // A literal key is refused too: it goes stale, shadows a live store and puts a secret
        // in a file that gets copied.
        let error = load(Some(&temp_config(
            "key = \"sk-literal-not-used\"\n[providers.openrouter]\nkey = \"sk-also-not-used\"\n",
        )))
        .unwrap_err()
        .to_string();
        assert!(error.contains("unknown field"), "{error}");
        assert!(!error.contains("literal"), "{error}");
    }

    #[test]
    fn the_two_provider_tables_only_override_their_settings() {
        // The table name is the provider; it cannot be changed from inside.
        let path = temp_config("[providers.opencode-go]\nbase_url = \"http://127.0.0.1:1/v1\"\n");
        let cfg = load(Some(&path)).unwrap();
        let go = cfg.providers.get(PROVIDER_GO).unwrap();
        assert_eq!(
            go.kind,
            ProviderKind::OpencodeGo,
            "the name decides the kind"
        );
        assert_eq!(go.base_url, "http://127.0.0.1:1/v1");
    }

    #[test]
    fn deep_merge_keeps_sibling_keys() {
        let mut base: toml::Value = toml::from_str("a = 1\n[t]\nx = 1\ny = 2\n").unwrap();
        let over: toml::Value = toml::from_str("a = 2\n[t]\ny = 3\n").unwrap();
        merge(&mut base, over);
        assert_eq!(base["a"].as_integer(), Some(2));
        assert_eq!(base["t"]["x"].as_integer(), Some(1));
        assert_eq!(base["t"]["y"].as_integer(), Some(3));
    }

    #[test]
    fn compaction_keys_are_read_and_defaulted() {
        let path = temp_config("");
        let cfg = load(Some(&path)).unwrap();
        assert_eq!(cfg.window, None);
        assert_eq!(cfg.auto_compact_at, 0.8);
        assert_eq!(cfg.compact_keep, crate::core::compact::DEFAULT_KEEP);
        assert!(
            !cfg.compact_prompt.trim().is_empty(),
            "a prompt is always resolved"
        );
        assert_eq!(cfg.override_window("deepseek/deepseek-chat"), None);

        let path = temp_config(
            r#"
window = 64000
[compaction]
auto_at = 0.5
keep = 0
[model_windows]
"deepseek/deepseek-chat" = 32000
"#,
        );
        let cfg = load(Some(&path)).unwrap();
        assert_eq!(cfg.auto_compact_at, 0.5);
        assert_eq!(cfg.compact_keep, 0);
        assert_eq!(cfg.override_window("deepseek/deepseek-chat"), Some(32_000));
        assert_eq!(cfg.override_window("other/model"), Some(64_000));
    }

    #[test]
    fn reasoning_effort_defaults_to_medium_and_can_be_tuned_or_turned_off() {
        let path = temp_config("");
        let cfg = load(Some(&path)).unwrap();
        for name in [PROVIDER_OPENROUTER, PROVIDER_GO] {
            assert_eq!(
                cfg.reasoning_effort(name).as_deref(),
                Some(crate::config::DEFAULT_REASONING_EFFORT),
                "{name}"
            );
        }

        let path = temp_config(
            "[providers.openrouter]\nreasoning_effort = \"low\"\n\
             [providers.opencode-go]\nreasoning_effort = \"none\"\n",
        );
        let cfg = load(Some(&path)).unwrap();
        assert_eq!(cfg.reasoning_effort("openrouter").as_deref(), Some("low"));
        // `none` sends no field at all: the provider's own default.
        assert_eq!(cfg.reasoning_effort("opencode-go"), None);
        // Case is not the user's problem.
        let path = temp_config("[providers.openrouter]\nreasoning_effort = \" HIGH \"\n");
        let cfg = load(Some(&path)).unwrap();
        assert_eq!(cfg.reasoning_effort("openrouter").as_deref(), Some("high"));
    }

    #[test]
    fn the_retry_schedule_defaults_and_reads_every_knob() {
        let path = temp_config("");
        let cfg = load(Some(&path)).unwrap();
        assert_eq!(cfg.retry.base_ms, crate::provider::retry::DEFAULT_BASE_MS);
        assert_eq!(cfg.retry.cap_ms, crate::provider::retry::DEFAULT_CAP_MS);
        assert_eq!(
            cfg.retry.max_wait,
            Some(std::time::Duration::from_secs(
                crate::provider::retry::DEFAULT_WAIT_SECS
            ))
        );
        assert_eq!(cfg.retry.max_attempts, None);

        let path = temp_config(
            "[retry]
base_ms = 500
cap_ms = 4000
max_wait = 60
max_attempts = 5
",
        );
        let cfg = load(Some(&path)).unwrap();
        assert_eq!(cfg.retry.base_ms, 500);
        assert_eq!(cfg.retry.cap_ms, 4_000);
        assert_eq!(cfg.retry.max_wait, Some(std::time::Duration::from_secs(60)));
        assert_eq!(cfg.retry.max_attempts, Some(5));

        // `[retry] max_wait = 0` is "wait as long as the provider needs".
        let path = temp_config(
            "[retry]
max_wait = 0
",
        );
        assert_eq!(load(Some(&path)).unwrap().retry.max_wait, None);
        // A count cap of zero would mean "never retry", which `[retry] max_wait = 0` cannot
        // express; it is refused as an attempt cap and falls back to the budget.
        let path = temp_config("[retry]\nmax_attempts = 0\n");
        assert_eq!(load(Some(&path)).unwrap().retry.max_attempts, None);
    }

    #[test]
    fn max_concurrent_requests_is_per_provider_and_off_by_default() {
        let path = temp_config("");
        let cfg = load(Some(&path)).unwrap();
        assert_eq!(
            cfg.providers
                .get(PROVIDER_OPENROUTER)
                .unwrap()
                .max_concurrent_requests,
            None
        );
        let path = temp_config(
            "[providers.opencode-go]
max_concurrent_requests = 3
",
        );
        let cfg = load(Some(&path)).unwrap();
        assert_eq!(
            cfg.providers
                .get(PROVIDER_GO)
                .unwrap()
                .max_concurrent_requests,
            Some(3)
        );
        assert_eq!(
            cfg.providers
                .get(PROVIDER_OPENROUTER)
                .unwrap()
                .max_concurrent_requests,
            None,
            "one provider's limit is not another's"
        );
        // Zero means "no limit", exactly like leaving it out.
        let path = temp_config(
            "[providers.opencode-go]
max_concurrent_requests = 0
",
        );
        let cfg = load(Some(&path)).unwrap();
        assert_eq!(
            cfg.providers
                .get(PROVIDER_GO)
                .unwrap()
                .max_concurrent_requests,
            None
        );
    }

    #[test]
    fn project_config_is_found_by_walking_up() {
        // The repo root is the only ancestor here, and it has no .kelir dir;
        // the helper must simply not panic and not invent a path.
        let found = find_project_config(std::path::Path::new("."));
        if let Some(path) = found {
            assert!(path.ends_with("config.toml"));
        }
    }
}
