//! Settings on disk (`~/.config/echoscribe/config.toml`), the paths EchoScribe uses, and the
//! one-time import from the old `cloud-dictate` script. API keys never live here: see `secrets`.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

pub fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/tmp"))
}

pub fn config_dir() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| home().join(".config")).join("echoscribe")
}

pub fn data_dir() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|| home().join(".local/share")).join("echoscribe")
}

pub fn runtime_dir() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("echoscribe")
}

/// `~/x` → `$HOME/x`.
pub fn expand(p: &str) -> PathBuf {
    match p.strip_prefix("~/") {
        Some(rest) => home().join(rest),
        None => PathBuf::from(p),
    }
}

pub fn config_path() -> PathBuf {
    config_dir().join("config.toml")
}

pub fn legacy_dir() -> PathBuf {
    home().join(".config/cloud-dictate")
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Word {
    pub word: String,
    #[serde(default)]
    pub aliases: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Rules {
    pub fillers: bool,
    pub corrections: bool,
    pub punctuation: bool,
    pub lists: bool,
    pub hinglish: bool,
}

impl Default for Rules {
    fn default() -> Self {
        Rules { fillers: true, corrections: true, punctuation: true, lists: true, hinglish: true }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Cleanup {
    /// `provider/model`, or `off` to type the raw transcript.
    pub engine: String,
    /// Transcriber id → run cleanup after it. Missing ids count as on.
    pub after: BTreeMap<String, bool>,
    pub preset: String,
    pub rules: Rules,
    /// Extra instructions appended to the cleanup prompt.
    pub custom: String,
}

impl Default for Cleanup {
    fn default() -> Self {
        Cleanup { engine: "sarvam/sarvam-105b-conversations".into(), after: BTreeMap::new(), preset: "Light".into(), rules: Rules::default(), custom: String::new() }
    }
}

impl Cleanup {
    pub fn runs_after(&self, transcriber: &str) -> bool {
        self.engine != "off" && self.after.get(transcriber).copied().unwrap_or(true)
    }

    /// Canonical cleanup strength: `Verbatim`, `Light` (default), `Balanced`, or `Polished`.
    /// Maps legacy preset names (`Clean` → `Light`, `Formal`/`Casual`/`Code` → `Balanced`).
    pub fn strength(&self) -> &'static str {
        match self.preset.as_str() {
            "Verbatim" => "Verbatim",
            "Balanced" | "Formal" | "Casual" | "Code" => "Balanced",
            "Polished" => "Polished",
            _ => "Light",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Overlay {
    pub position: String,
    pub size: String,
    pub wave: String,
    pub resting_dot: bool,
    pub show_result: bool,
    pub fire: bool,
    pub spark: bool,
    /// What the capsule is made of while you speak: `Inferno`, `Storm`, `Aurora` or `Minimal`.
    pub skin: String,
}

impl Default for Overlay {
    fn default() -> Self {
        Overlay { position: "Bottom".into(), size: "Regular".into(), wave: "Bars".into(), resting_dot: false, show_result: true, fire: false, spark: true, skin: "Inferno".into() }
    }
}

/// A named voice for the cleanup step.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Personality {
    pub id: String,
    pub name: String,
    /// 0 very casual … 4 very formal.
    pub formality: u8,
    /// `Keep` or `Tighten`.
    pub length: String,
    /// `Normal` or `lowercase`.
    pub caps: String,
    pub emoji: bool,
    /// `As spoken`, `English` or `Hinglish`.
    pub language: String,
    pub prompt: String,
    pub examples: Vec<(String, String)>,
}

impl Default for Personality {
    fn default() -> Self {
        Personality { id: "clean".into(), name: "Clean".into(), formality: 2, length: "Keep".into(), caps: "Normal".into(), emoji: false, language: "As spoken".into(), prompt: String::new(), examples: Vec::new() }
    }
}

fn persona(id: &str, name: &str, formality: u8, length: &str, caps: &str, emoji: bool, language: &str, prompt: &str, ex: &[(&str, &str)]) -> Personality {
    Personality {
        id: id.into(),
        name: name.into(),
        formality,
        length: length.into(),
        caps: caps.into(),
        emoji,
        language: language.into(),
        prompt: prompt.into(),
        examples: ex.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect(),
    }
}

pub fn default_personalities() -> Vec<Personality> {
    vec![
        persona("clean", "Clean", 2, "Keep", "Normal", false, "As spoken", "Natural and faithful. Keep the speaker's exact wording and tone; only remove fillers and fix punctuation.", &[]),
        persona(
            "casual",
            "Casual chat",
            1,
            "Keep",
            "lowercase",
            true,
            "As spoken",
            "Relaxed chat message between colleagues or friends. Keep the speaker's natural slang and phrasing. Skip the full stop at the very end.",
            &[("um yeah so i think we should probably push it to tomorrow honestly", "yeah i think we should probably push it to tomorrow honestly")],
        ),
        persona(
            "formal",
            "Formal email",
            4,
            "Keep",
            "Normal",
            false,
            "English",
            "Polished and courteous, suitable for email to a client or manager. Full sentences, no slang.",
            &[("hey can you send me the report by friday thanks", "Hi, could you please send me the report by Friday? Thank you.")],
        ),
        persona(
            "dev",
            "Developer",
            2,
            "Keep",
            "Normal",
            false,
            "English",
            "Code-aware. Keep identifiers, file paths, flags and commands literal. Do not rewrite conversational prompts into commit messages; only wrap explicit code symbols, file paths or CLI flags in backticks when markdown is allowed.",
            &[("rename the hyper land bind to control r and add the release handler", "Rename the Hyprland bind to `CONTROL_R` and add the release handler.")],
        ),
        persona(
            "hinglish",
            "Hinglish friend",
            1,
            "Keep",
            "lowercase",
            true,
            "Hinglish",
            "Warm, informal Hinglish exactly as people text in India. Latin script only.",
            &[("कल मिलते हैं bro, dinner पे चलें", "kal milte hain bro, dinner pe chalein?")],
        ),
        persona("verbatim", "Verbatim", 2, "Keep", "Normal", false, "As spoken", "Change as little as possible: only punctuation, capitalization and obvious spacing.", &[]),
    ]
}

/// How text from one app should be shaped and put in.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AppRule {
    pub id: String,
    pub name: String,
    /// `Chat`, `Email`, `Code`, `Terminal`, `Notes`, `Docs`, `Other`.
    pub group: String,
    /// Case-insensitive substrings; empty matches anything. Both must match.
    pub class: String,
    pub title: String,
    /// A personality id, or empty for the default.
    pub personality: String,
    /// `Type`, `Paste`, `Rich`, `Terminal`.
    pub output: String,
    /// `Enter` or `Shift+Enter`.
    pub newline: String,
    pub markdown: bool,
    pub auto_send: bool,
    pub cleanup: bool,
    /// Extra vocabulary for this app, added to your words.
    pub words: Vec<String>,
    /// Never send audio from this app to the cloud; use the local model.
    pub local_only: bool,
}

impl Default for AppRule {
    fn default() -> Self {
        AppRule {
            id: "rule".into(),
            name: "New rule".into(),
            group: "Other".into(),
            class: String::new(),
            title: String::new(),
            personality: String::new(),
            output: "Type".into(),
            newline: "Enter".into(),
            markdown: false,
            auto_send: false,
            cleanup: true,
            words: Vec::new(),
            local_only: false,
        }
    }
}

fn rule(id: &str, name: &str, group: &str, class: &str, title: &str, personality: &str, output: &str, newline: &str, markdown: bool, auto_send: bool) -> AppRule {
    AppRule {
        id: id.into(),
        name: name.into(),
        group: group.into(),
        class: class.into(),
        title: title.into(),
        personality: personality.into(),
        output: output.into(),
        newline: newline.into(),
        markdown,
        auto_send,
        cleanup: true,
        words: Vec::new(),
        local_only: false,
    }
}

pub fn default_rules() -> Vec<AppRule> {
    vec![
        rule("slack", "Slack", "Chat", "slack", "", "casual", "Type", "Shift+Enter", true, true),
        rule("slack-web", "Slack (browser)", "Chat", "", "slack", "casual", "Type", "Shift+Enter", true, true),
        rule("discord", "Discord", "Chat", "discord", "", "casual", "Type", "Shift+Enter", true, true),
        rule("whatsapp", "WhatsApp", "Chat", "", "whatsapp", "hinglish", "Type", "Shift+Enter", false, true),
        rule("telegram", "Telegram", "Chat", "telegram", "", "casual", "Type", "Shift+Enter", false, true),
        rule("gmail", "Gmail", "Email", "", "gmail", "formal", "Rich", "Enter", true, false),
        rule("thunderbird", "Thunderbird", "Email", "thunderbird", "", "formal", "Rich", "Enter", true, false),
        rule("code", "Code editors", "Code", "zed|code|cursor|jetbrains", "", "dev", "Type", "Enter", true, false),
        rule("terminal", "Terminals", "Terminal", "ghostty|alacritty|kitty|foot|wezterm", "", "dev", "Terminal", "Shift+Enter", false, false),
        rule("obsidian", "Obsidian", "Notes", "obsidian", "", "clean", "Paste", "Enter", true, false),
        rule("docs", "Google Docs", "Docs", "", "google docs", "clean", "Rich", "Enter", true, false),
    ]
}

/// A one-press transform for the selected text.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Action {
    pub id: String,
    pub name: String,
    pub prompt: String,
    /// `Replace`, `Below` or `Copy`.
    pub output: String,
    /// A personality id, or empty for none.
    pub personality: String,
    /// Other actions to run after this one, in order.
    pub chain: Vec<String>,
    /// App groups where this action ranks first in the palette.
    pub groups: Vec<String>,
}

impl Default for Action {
    fn default() -> Self {
        Action { id: "action".into(), name: "New action".into(), prompt: String::new(), output: "Replace".into(), personality: String::new(), chain: Vec::new(), groups: Vec::new() }
    }
}

/// A spoken form: choose it, speak, and the template shapes what you said.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Template {
    pub id: String,
    pub name: String,
    pub prompt: String,
}

pub fn default_templates() -> Vec<Template> {
    let t = |id: &str, name: &str, prompt: &str| Template { id: id.into(), name: name.into(), prompt: prompt.into() };
    vec![
        t("standup", "Status update", "Turn what I said into a standup update with three short sections: Done, Next, Blockers (write 'None' if I mentioned none). Bullets, no fluff."),
        t("email", "Email from notes", "Write a complete, courteous email from what I said: greeting, the point in the first line, details, a clear ask, sign-off."),
        t("pr", "Pull request description", "Write a pull request description: a one-line summary, a 'What changed' bullet list, and a 'How to test' list."),
        t("tweet", "Post", "Write a punchy social post (under 280 characters) from what I said. No hashtags unless I said them."),
    ]
}

/// A spoken phrase that runs a shell command.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Macro {
    pub phrase: String,
    pub command: String,
    /// Ask for a second press before running.
    pub confirm: bool,
}

/// A saved set of models, voices and app rules you can switch between.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Profile {
    pub name: String,
    pub model: String,
    pub cleanup_engine: String,
    pub persona_mode: String,
    pub default_persona: String,
    pub rules: Vec<AppRule>,
    pub words: Vec<Word>,
}

pub fn default_actions() -> Vec<Action> {
    let a = |id: &str, name: &str, prompt: &str, output: &str| Action { id: id.into(), name: name.into(), prompt: prompt.into(), output: output.into(), ..Action::default() };
    vec![
        a("fix", "Fix grammar", "Fix grammar, spelling and punctuation. Change nothing else.", "Replace"),
        a("formal", "Make formal", "Rewrite in a polished, courteous, professional tone.", "Replace"),
        a("casual", "Make casual", "Rewrite as a relaxed, friendly chat message.", "Replace"),
        a("shorter", "Shorter", "Make it about half as long. Keep every important fact.", "Replace"),
        a("bullets", "Bullet points", "Turn this into a concise Markdown bullet list.", "Replace"),
        a("hindi", "To Hindi", "Translate into natural Hindi in Devanagari.", "Replace"),
        a("english", "To English", "Translate into natural English.", "Replace"),
        a("hinglish", "To Hinglish", "Rewrite in natural Latin-script Hinglish, as people text in India.", "Replace"),
        a("summary", "Summarize", "Summarize in two or three sentences.", "Below"),
        a("explain", "Explain", "Explain this simply, in a few sentences, for someone new to it.", "Below"),
        Action { groups: vec!["Email".into()], ..a("polish", "Polish email", "Make this a clear, courteous email. Keep every fact. Add a greeting and sign-off only if missing.", "Replace") },
        Action { chain: vec!["fix".into(), "formal".into(), "shorter".into()], groups: vec!["Email".into(), "Docs".into()], ..a("tighten", "Fix → formal → shorter", "Fix grammar and spelling.", "Replace") },
        a("commit", "Commit message", "Write a conventional git commit message (subject under 60 characters, blank line, short body) describing this change.", "Replace"),
        a("reply", "Draft a reply", "Draft a short, friendly reply to this message.", "Below"),
    ]
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Snippet {
    pub trigger: String,
    pub text: String,
}

const CURRENT_CONFIG_VERSION: u32 = 2;

fn legacy_version() -> u32 {
    0
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Config {
    #[serde(default = "legacy_version")]
    pub config_version: u32,
    pub enabled: bool,
    /// Default transcriber, `provider/model`.
    pub model: String,
    /// Model used by `echoscribe toggle --slot alt` (F9) and `--slot indic` (Super Ctrl X).
    pub alt_model: String,
    pub indic_model: String,
    pub cleanup: Cleanup,
    pub words: Vec<Word>,
    /// Fuzzy match threshold, percent.
    pub fuzzy: u8,
    pub overlay: Overlay,
    pub min_ms: u32,
    /// Extra milliseconds to keep recording after releasing push-to-talk so the final syllable isn't clipped.
    pub release_tail_ms: u32,
    pub max_seconds: u32,
    pub add_space: bool,
    pub restore_clipboard: bool,
    pub sounds: bool,
    pub reduce_motion: bool,
    pub history_days: u32,
    pub imported_legacy: bool,
    pub personalities: Vec<Personality>,
    /// A personality id used everywhere, or `auto` to follow app rules.
    pub persona_mode: String,
    pub default_persona: String,
    pub rules: Vec<AppRule>,
    pub default_rule: AppRule,
    pub actions: Vec<Action>,
    pub snippets: Vec<Snippet>,
    /// Model for command mode and actions (`provider/model`).
    pub assistant: String,
    /// Command mode with nothing selected writes new text.
    pub write_mode: bool,
    /// Send the focused window's title to the cleanup model, for spelling names.
    pub share_title: bool,
    pub whisper_boost: bool,
    /// Stream audio to Deepgram for live words in the overlay.
    pub live_text: bool,
    pub dismissed_words: Vec<String>,

    // Speed
    /// Paste instead of typing when the text is longer than this many characters.
    pub paste_over: usize,
    /// Keep the mic warm with a short rolling buffer so the first word isn't clipped.
    pub preroll: bool,
    /// Send short clips to two transcribers at once and use whichever answers first.
    pub race: bool,
    /// Tried in order when the chosen transcriber fails.
    pub fallbacks: Vec<String>,
    /// Clean up finished sentences while you're still talking.
    pub speculate: bool,
    /// Use the Indic model automatically when the app's personality writes Hinglish.
    pub route_indic: bool,

    // Accuracy and context
    /// Read the text around the cursor (AT-SPI) for spacing, capitals and password fields.
    pub caret_context: bool,
    /// OCR the focused window for names (needs grim and tesseract).
    pub screen_context: bool,
    /// Give command mode's Write the clipboard as the message being replied to.
    pub reply_context: bool,
    /// Words the transcriber is less sure of than this (percent) are flagged.
    pub unsure_below: u8,
    pub project_dirs: Vec<String>,
    /// Learn words you correct right after dictating.
    pub learn_edits: bool,

    // Voice commands, macros, hooks, templates
    pub voice_commands: bool,
    pub macros: Vec<Macro>,
    /// Shell command run after each dictation; gets the text on stdin and details in env.
    pub post_hook: String,
    pub templates: Vec<Template>,
    /// Actions use the clipboard when nothing is selected.
    pub action_clipboard: bool,
    pub longform_minutes: u32,
    /// Shortcuts the user changed, by action id (see `hypr::ACTS`), in Hyprland's spelling.
    /// A missing action keeps its default; an empty string means no shortcut.
    pub hotkeys: BTreeMap<String, String>,

    // Local model, privacy, money
    pub local_bin: String,
    pub local_model: String,
    /// Mask card numbers, codes and keys before text goes to a cleanup model.
    pub redact: bool,
    /// Monthly budget in USD; 0 means none.
    pub budget: f32,
    /// Stop cloud calls at the budget instead of only warning.
    pub budget_block: bool,
    pub encrypt_history: bool,
    /// No history, no learning, no hooks.
    pub incognito: bool,
    pub health_checks: bool,

    // Look, profiles, sync, devices
    pub follow_theme: bool,
    pub profiles: Vec<Profile>,
    pub profile: String,
    /// Folder shared with other devices (EchoFlow on Android, another laptop): words,
    /// personalities and snippets are merged through it.
    pub sync_dir: String,
    /// Accept audio from a phone (EchoConnect) on the local network.
    pub remote_mic: bool,
    pub remote_port: u16,
    pub remote_token: String,
    pub tts_voice: String,
    pub onboarded: bool,
    /// Microphone: a PipeWire node name, "" for the default, or "phone" (EchoConnect).
    pub mic: String,
    /// The deterministic text pass (see `format`).
    pub spoken_punctuation: bool,
    pub backtrack: bool,
    pub numerals: bool,
    pub addresses: bool,
    pub spelling: bool,
    /// Trim silence before upload, skip clips with no speech, drop invented "Thank you."s.
    pub silence_guard: bool,
    /// "auto" (code editors and terminals), "on" or "off".
    pub code_mode: String,
    /// Quick switch: everything comes out as Latin-script Hinglish, transcribed by the Indic model.
    pub hinglish: bool,
    /// Talk to EchoConnect through EchoFiles' phone link.
    pub phone_bridge: bool,
    /// The Home setup checklist was put away.
    pub setup_dismissed: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            config_version: CURRENT_CONFIG_VERSION,
            enabled: true,
            model: "deepgram/nova-3".into(),
            alt_model: "deepgram/nova-3".into(),
            indic_model: "sarvam/saaras:v4".into(),
            cleanup: Cleanup::default(),
            words: ["EchoScribe", "Hyprland", "Omarchy", "Sarvam", "Deepgram", "OpenRouter", "Rune"]
                .iter()
                .map(|w| Word { word: (*w).into(), aliases: Vec::new() })
                .collect(),
            fuzzy: 88,
            overlay: Overlay::default(),
            min_ms: 400,
            release_tail_ms: 280,
            max_seconds: 120,
            add_space: false,
            restore_clipboard: true,
            sounds: false,
            reduce_motion: false,
            history_days: 30,
            imported_legacy: false,
            personalities: default_personalities(),
            persona_mode: "auto".into(),
            default_persona: "clean".into(),
            rules: default_rules(),
            default_rule: AppRule { id: "default".into(), name: "Everything else".into(), ..AppRule::default() },
            actions: default_actions(),
            snippets: vec![Snippet { trigger: "my signature".into(), text: "Thanks and regards,".into() }],
            assistant: "sarvam/sarvam-105b-conversations".into(),
            write_mode: true,
            share_title: false,
            whisper_boost: false,
            live_text: true,
            dismissed_words: Vec::new(),
            paste_over: 160,
            preroll: true,
            race: false,
            fallbacks: vec!["deepgram/nova-3".into(), "groq/whisper-large-v3-turbo".into(), "sarvam/saaras:v4".into(), "local/whisper".into()],
            speculate: true,
            route_indic: true,
            caret_context: true,
            screen_context: false,
            reply_context: true,
            unsure_below: 60,
            project_dirs: vec!["~/Projects".into()],
            learn_edits: true,
            voice_commands: true,
            macros: Vec::new(),
            post_hook: String::new(),
            templates: default_templates(),
            action_clipboard: true,
            longform_minutes: 180,
            hotkeys: BTreeMap::new(),
            local_bin: "whisper-cli".into(),
            local_model: "~/.local/share/whisper/ggml-base.en.bin".into(),
            redact: true,
            budget: 0.0,
            budget_block: false,
            encrypt_history: false,
            incognito: false,
            health_checks: true,
            follow_theme: false,
            profiles: Vec::new(),
            profile: String::new(),
            sync_dir: String::new(),
            remote_mic: false,
            remote_port: 7787,
            remote_token: String::new(),
            tts_voice: "anushka".into(),
            onboarded: false,
            mic: String::new(),
            spoken_punctuation: true,
            backtrack: true,
            numerals: true,
            addresses: true,
            spelling: true,
            silence_guard: true,
            code_mode: "auto".into(),
            hinglish: false,
            phone_bridge: true,
            setup_dismissed: false,
        }
    }
}

impl Config {
    pub fn load() -> Config {
        let Some(raw) = std::fs::read_to_string(config_path()).ok() else {
            return Config::default();
        };
        let mut cfg: Config = toml::from_str(&raw).unwrap_or_default();
        if cfg.migrate() {
            let _ = cfg.save();
        }
        cfg
    }

    /// One-time migration for configs created before v2 (tightens unsafe fuzzy thresholds,
    /// enables pre-roll, normalizes legacy cleanup presets and over-aggressive stock personas).
    pub fn migrate(&mut self) -> bool {
        if self.config_version >= CURRENT_CONFIG_VERSION {
            return false;
        }
        if self.fuzzy < 84 {
            self.fuzzy = 88;
        }
        self.cleanup.preset = self.cleanup.strength().to_string();
        self.preroll = true;
        if self.release_tail_ms == 0 {
            self.release_tail_ms = 280;
        }
        let defaults = default_personalities();
        for p in &mut self.personalities {
            if p.id == "dev" && p.length == "Tighten" && p.prompt.contains("Commit-message style when it reads like one") {
                if let Some(d) = defaults.iter().find(|x| x.id == "dev") {
                    p.length = d.length.clone();
                    p.prompt = d.prompt.clone();
                }
            } else if p.id == "casual" && p.length == "Tighten" && p.prompt.contains("Relaxed chat message between colleagues or friends") {
                if let Some(d) = defaults.iter().find(|x| x.id == "casual") {
                    p.length = d.length.clone();
                    p.prompt = d.prompt.clone();
                }
            }
        }
        self.config_version = CURRENT_CONFIG_VERSION;
        true
    }

    pub fn save(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(config_dir())?;
        let text = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        let tmp = config_path().with_extension("toml.tmp");
        std::fs::write(&tmp, text)?;
        std::fs::rename(tmp, config_path())
    }

    /// Saves the current models, voices and rules as a profile (replacing one of the same name).
    pub fn snapshot(&mut self, name: &str) {
        let p = Profile {
            name: name.to_string(),
            model: self.model.clone(),
            cleanup_engine: self.cleanup.engine.clone(),
            persona_mode: self.persona_mode.clone(),
            default_persona: self.default_persona.clone(),
            rules: self.rules.clone(),
            words: self.words.clone(),
        };
        self.profiles.retain(|x| x.name != name);
        self.profiles.push(p);
        self.profile = name.to_string();
    }

    pub fn apply_profile(&mut self, name: &str) -> bool {
        let Some(p) = self.profiles.iter().find(|p| p.name == name).cloned() else { return false };
        self.model = p.model;
        self.cleanup.engine = p.cleanup_engine;
        self.persona_mode = p.persona_mode;
        self.default_persona = p.default_persona;
        self.rules = p.rules;
        self.words = p.words;
        self.profile = p.name;
        true
    }

    pub fn persona(&self, id: &str) -> Personality {
        self.personalities.iter().find(|p| p.id == id).cloned().or_else(|| self.personalities.first().cloned()).unwrap_or_default()
    }

    /// The rule for a window, falling back to the default rule.
    pub fn rule_for(&self, class: &str, title: &str) -> AppRule {
        let (class, title) = (class.to_lowercase(), title.to_lowercase());
        let hit = |pat: &str, hay: &str| pat.is_empty() || pat.to_lowercase().split('|').any(|p| !p.trim().is_empty() && hay.contains(p.trim()));
        self.rules
            .iter()
            .find(|r| !(r.class.is_empty() && r.title.is_empty()) && hit(&r.class, &class) && hit(&r.title, &title))
            .cloned()
            .unwrap_or_else(|| self.default_rule.clone())
    }

    /// The personality in force for a rule: a pinned one wins over the app's.
    pub fn persona_for(&self, rule: &AppRule) -> Personality {
        if self.persona_mode != "auto" {
            return self.persona(&self.persona_mode);
        }
        let id = if rule.personality.is_empty() { self.default_persona.clone() } else { rule.personality.clone() };
        self.persona(&id)
    }

    pub fn model_for_slot(&self, slot: &str) -> String {
        match slot {
            "alt" => self.alt_model.clone(),
            "indic" => self.indic_model.clone(),
            _ => self.model.clone(),
        }
    }
}

/// What the old script's env files hold.
#[derive(Clone, Debug, Default)]
pub struct Legacy {
    pub keys: Vec<(String, String)>,
    pub provider: Option<String>,
    pub deepgram_model: Option<String>,
    pub hinglish: Option<bool>,
    pub max_seconds: Option<u32>,
    pub format_base: Option<String>,
    pub found: bool,
}

fn parse_env(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|l| {
            let l = l.trim();
            if l.starts_with('#') || l.is_empty() {
                return None;
            }
            let (k, v) = l.split_once('=')?;
            Some((k.trim().to_string(), env_value(v)))
        })
        .collect()
}

/// A shell-style value: quoted up to its closing quote, or bare up to a ` #` comment. The
/// keys EchoScribe scrubs read `KEY=""  # moved…`, which must come back empty, not as a key.
fn env_value(v: &str) -> String {
    let v = v.trim();
    match v.chars().next() {
        Some(q @ ('"' | '\'')) => v[1..].split(q).next().unwrap_or("").to_string(),
        _ => v.split(" #").next().unwrap_or("").trim().to_string(),
    }
}

pub fn read_legacy() -> Legacy {
    let dir = legacy_dir();
    let mut out = Legacy::default();
    let mut vars = Vec::new();
    for f in ["config.env", "settings.env"] {
        if let Ok(t) = std::fs::read_to_string(dir.join(f)) {
            out.found = true;
            vars.extend(parse_env(&t));
        }
    }
    for (k, v) in vars {
        match k.as_str() {
            "DEEPGRAM_API_KEY" if !v.is_empty() => out.keys.push(("deepgram".into(), v)),
            "SARVAM_API_KEY" if !v.is_empty() => out.keys.push(("sarvam".into(), v)),
            "FORMAT_API_KEY" if !v.is_empty() => out.keys.push(("format".into(), v)),
            "PROVIDER" => out.provider = Some(v),
            "DEEPGRAM_MODEL" => out.deepgram_model = Some(v),
            "SARVAM_HINGLISH" => out.hinglish = Some(v == "1"),
            "MAX_SECONDS" => out.max_seconds = v.parse().ok(),
            "FORMAT_BASE_URL" => out.format_base = Some(v),
            _ => {}
        }
    }
    // A formatter key belongs to whichever OpenAI-compatible host it pointed at.
    let base = out.format_base.clone().unwrap_or_default();
    for (p, _) in out.keys.iter_mut() {
        if p == "format" {
            *p = if base.contains("openrouter") { "openrouter".into() } else { "groq".into() };
        }
    }
    out
}

/// Blanks the key values in the legacy `config.env`, keeping every other line.
pub fn scrub_legacy_keys() -> std::io::Result<()> {
    let path = legacy_dir().join("config.env");
    let text = std::fs::read_to_string(&path)?;
    let out: Vec<String> = text
        .lines()
        .map(|l| {
            let t = l.trim_start();
            for k in ["DEEPGRAM_API_KEY", "SARVAM_API_KEY", "FORMAT_API_KEY"] {
                if t.starts_with(&format!("{k}=")) {
                    return format!("{k}=\"\"  # moved to the system keyring by EchoScribe");
                }
            }
            l.to_string()
        })
        .collect();
    std::fs::write(path, out.join("\n") + "\n")
}

impl Config {
    /// Code mode for an app: "auto" means code editors and terminals.
    pub fn code_for(&self, rule: &AppRule) -> bool {
        match self.code_mode.as_str() {
            "on" => true,
            "off" => false,
            _ => matches!(rule.group.as_str(), "Code" | "Terminal"),
        }
    }

    pub fn format_opts(&self, code: bool, whisper_phantoms: bool) -> crate::format::Opts {
        crate::format::Opts {
            phantom: self.silence_guard,
            whisper_phantoms,
            punctuation: self.spoken_punctuation,
            backtrack: self.backtrack,
            numbers: self.numerals,
            addresses: self.addresses,
            spelling: self.spelling,
            code,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrubbed_legacy_keys_read_back_empty() {
        let vars = parse_env("DEEPGRAM_API_KEY=\"\"  # moved to the system keyring by EchoScribe\nSARVAM_API_KEY='abc' # mine\nPROVIDER=deepgram # fast\nMAX_SECONDS=90");
        assert_eq!(vars[0], ("DEEPGRAM_API_KEY".into(), String::new()));
        assert_eq!(vars[1].1, "abc");
        assert_eq!(vars[2].1, "deepgram");
        assert_eq!(vars[3].1, "90");
    }

    #[test]
    fn legacy_config_migrates_safely_once() {
        let raw = r#"
fuzzy = 74
preroll = false

[cleanup]
preset = "Clean"
"#;
        let mut cfg: Config = toml::from_str(raw).unwrap();
        assert_eq!(cfg.config_version, 0);
        assert!(cfg.migrate());
        assert_eq!(cfg.config_version, CURRENT_CONFIG_VERSION);
        assert_eq!(cfg.fuzzy, 88);
        assert!(cfg.preroll);
        assert_eq!(cfg.release_tail_ms, 280);
        assert_eq!(cfg.cleanup.preset, "Light");
        // Second call is a no-op so subsequent user edits are never overwritten.
        cfg.preroll = false;
        assert!(!cfg.migrate());
        assert!(!cfg.preroll);
    }
}
