# EchoScribe

Hold Right Ctrl, speak, it writes. Cloud dictation for Hyprland/Omarchy, built with
[Rune](https://github.com/anomalyco/rune).

- **Transcribe** with Deepgram (nova-3), Sarvam (saaras:v4), Fish Audio (transcribe-2-pro),
  Groq Whisper, or any OpenRouter model that accepts audio.
- **Clean up** every transcript the same way, whichever model heard it: Sarvam 105B by default,
  or Sarvam M, Groq Llama, Claude Haiku / Gemini Flash through OpenRouter, or off. Switch it per
  transcriber.
- **Your words**: a dictionary sent to the transcriber as hints, given to the cleanup model, and
  matched locally so close misses ("echo scribe", "hyper land", "sarvum") get your exact spelling.
- **Keys in the system keyring** (Secret Service via `secret-tool`), never in plain files. First
  run imports the keys from `~/.config/cloud-dictate/config.env` and blanks them there.
- **App detection**: the focused Hyprland window picks a rule: its personality, how text goes in
  (typed, pasted, rich-text paste for Gmail/Docs, Ctrl+Shift+V for terminals), Shift+Enter line
  breaks for chat apps, Markdown on/off, and "…send it" to press Enter.
- **Personalities**: Clean, Casual chat, Formal email, Developer, Hinglish friend, Verbatim, or
  your own (formality, length, lowercase, emoji, language, instructions, examples). Follow each
  app, or pin one everywhere (Super Ctrl P cycles).
- **Command mode** (hold Right Alt): with text selected, say what to change and it's replaced;
  with nothing selected, say what to write.
- **Actions**: one-press transforms of the selection (fix grammar, formal, shorter, bullets,
  translate, Hinglish, summarize, commit message, reply…) from the palette (Super Ctrl Space)
  or bound to keys (`echoscribe action <id>`).
- **Snippets**, **hands-free** (double-tap Right Ctrl, tap to send), **undo** (Super Ctrl Z),
  **whisper mode**, **live words** while you speak (Deepgram streaming), and **suggested words**
  learned from what you dictate.
- **Faster**: live words, cleanup that runs while you're still talking, a warm 0.6 s mic
  buffer so first words aren't clipped, optional racing of two transcribers, fallbacks when a
  provider fails, and long text pasted instead of typed.
- **Context**: reads the text around the cursor (AT-SPI) for spacing and capitals, refuses
  password fields, sends the window title and (optionally) OCR'd names on screen as spelling
  hints, and uses the clipboard as the message you're replying to in Write mode.
- **Voice commands**: "delete that", "press enter", "select that", "make that shorter",
  "read that", and "run <phrase>" macros (asks first by default).
- **Notes**: Super Ctrl N dictates into a scratchpad, Super Ctrl L records long-form (meetings)
  with a summary afterwards, and dropping an audio file on the window transcribes it.
- **Templates**: talk loosely, get a standup, email, PR description or tweet
  (`echoscribe template <id>`).
- **Retry** (Super Ctrl R): a failed dictation keeps its audio so nothing you said is lost.
- **Read aloud** (Super Ctrl S) with Sarvam's voices.
- **Privacy**: incognito (Super Ctrl I), secrets masked before any model sees them, encrypted
  history, a local whisper.cpp model for offline use and for apps marked local-only.
- **Spending**: per-provider monthly estimate, a budget that warns at 80% and can stop calls.
- **Profiles** (work / personal), **sync** of words, personalities and snippets through a folder,
  **phone as microphone** over Wi-Fi, a **post-dictation hook**, History with stats (pace, time
  saved, streak), editing and re-cleaning, and Ctrl K to jump to any setting.
- **Phone as microphone** through EchoConnect, over the link EchoFiles already keeps with it
  (paired, TLS, Wi-Fi or Bluetooth). Dictate from the phone's Dictate screen or Quick Settings
  tile, or pick Phone in the mic picker and Right Ctrl uses its mic. EchoFiles bridges the
  `echofiles.scribe` packets to EchoScribe's socket; no second pairing, no plaintext audio.
- **Mic picker** (PipeWire inputs + phone), a warning when the mic gives nothing, and capture
  that survives a USB mic being unplugged.
- **A deterministic text pass** before any model: spoken punctuation ("comma", "new
  paragraph"), backtracking ("scratch that", "2 pm, actually 3 pm"), numbers/times/money,
  emails and links ("ravi at echo dot dev"), spelling mode ("spell r a v i"), and a silence
  guard (no clips without speech, no invented "Thank you.").
- **Code mode** (editors and terminals, or everywhere): "camel case user id" → `userId`, symbol
  words, and your repo, branch and file names as spelling hints. **Hinglish switch**: Indic
  model, Latin script, in every app.
- **Pause** (Super Ctrl .), **paste last** (Super Ctrl V), **undo cleanup** (Super Ctrl U), and a
  **landing pad** that holds text when nothing was focused instead of losing it.
- **Advanced**: "What left this machine" (every network call: where, why, how much, which
  context — never the content), the app log, diagnostics (`echoscribe doctor`), settings
  export/import.
- **The overlay**: a layer-shell capsule of dark glass in a liquid-metal bezel, in four skins:
  Inferno (flames as tall as your voice is loud), Storm (lightning on its edge), Aurora (a
  flowing halo) and Minimal. It charges blue while it works and throws sparks when the words land.
- **The window**: a fader rail (a bead of chrome slides to the page you're on), a floating glass
  console with a live level meter, and Home's instrument: a glass disc your waveform runs
  through, with real fire, lightning and sparks from [rune-fx](https://github.com/anomalyco/rune).

## Build

```sh
cargo build --release          # uses the pinned toolchain in rust-toolchain.toml (1.99.1)
install -Dm755 target/release/echoscribe ~/.local/bin/echoscribe
```

Needs at run time: `pw-record` (or `ffmpeg`), `wtype`, `wl-copy`, `secret-tool`. Optional:
`grim` + `tesseract` (screen names), `whisper-cli` + a ggml model (offline), `pw-play` (read
aloud), the AT-SPI bus (cursor context).

## Use

```sh
echoscribe              # open the window (starts the background app if needed)
echoscribe daemon       # background only: overlay + hotkey commands
echoscribe bindings     # write ~/.config/hypr/echoscribe.lua and load it last from hyprland.lua
```

You don't have to run `bindings` yourself: on every start under Hyprland, the installed app
writes `~/.config/hypr/echoscribe.lua`, adds one `pcall(dofile, …)` line to the end of
`hyprland.lua` (backed up to `hyprland.lua.bak.echoscribe` first) and reloads Hyprland. Each key
is unbound before it's bound, so EchoScribe's shortcuts win over Omarchy's defaults and your
`bindings.lua`. A build run from `target/` leaves them alone.

The defaults are Right Ctrl (hold to talk, double-tap for hands-free), Right Alt (command
mode), Super Ctrl Space (actions palette), Super Ctrl P (next personality), Super Ctrl Z
(undo), Super Ctrl R (retry), Super Ctrl N (note), Super Ctrl L (long-form), Super Ctrl S
(read aloud), Super Ctrl I (incognito), Super Ctrl . (pause), Super Ctrl V (paste last),
Super Ctrl U (undo cleanup), Super Ctrl H (Hinglish), Super Ctrl C (code mode), F9 ("alt"
model) and Super Ctrl X ("indic" model). Change any of them on the Hotkeys page: click a
shortcut and press the keys (Escape cancels, Backspace clears). Every hint in the app and the
overlay follows what you set; press `?` in the window for the full sheet.

Add to your Hyprland config, so the palette floats and the overlay gets real glass:

```
windowrule = float, title:^(EchoScribe Actions)$
windowrule = center, title:^(EchoScribe Actions)$
windowrule = pin, title:^(EchoScribe Actions)$
windowrule = float, title:^(EchoScribe Landing)$
windowrule = center, title:^(EchoScribe Landing)$
windowrule = pin, title:^(EchoScribe Landing)$
layerrule = blur, echoscribe-overlay
layerrule = ignorealpha 0.05, echoscribe-overlay
```

For the Omarchy bar, `echoscribe status --follow` prints the same JSON the old
`cloud-dictate-status` did (`idle`, `recording`, `transcribing`).

## Files

| What | Where |
| --- | --- |
| Settings | `~/.config/echoscribe/config.toml` |
| History (text only) | `~/.local/share/echoscribe/history.jsonl` |
| Socket and state | `$XDG_RUNTIME_DIR/echoscribe/` |
| API keys | system keyring, `service=echoscribe provider=<name>` |

## Develop

```sh
cargo test                                   # matcher, formatter, shortcuts, history dates
echoscribe snap out.png providers            # headless render of a page (scenes in src/ui/mod.rs)
echoscribe snap out.png models --size 1024x680   # the same at a tiled window's width
```

`src/engine.rs` is the dictation state machine, `src/providers.rs` the API calls,
`src/ui/` the Rune views (`kit.rs` holds the lit materials).
