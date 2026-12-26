use crate::config::ShortcutSettings;
use std::time::Instant;

/// Platform-agnostic logical key code consumed by `zime-runtime`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeyCode {
    Char(char),
    Digit(u8),
    Numpad(u8),
    NumpadDecimal,
    Space,
    Enter,
    Backspace,
    Escape,
    Tab,
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
    SingleQuote,
    Minus,
    Equal,
    LeftBracket,
    RightBracket,
    Comma,
    Period,
    Semicolon,
    Slash,
    Backslash,
    Grave,
    Shift,
    LShift,
    RShift,
    Ctrl,
    LCtrl,
    RCtrl,
    Alt,
    LAlt,
    RAlt,
    F(u8),
    Other(u32),
}

impl KeyCode {
    /// Convert a Windows Virtual-Key code + optional resolved character into a platform-agnostic `KeyCode`.
    pub fn from_win32_vk(vk: u32, ch: Option<char>) -> Self {
        match vk {
            0x20 => Self::Space,
            0x0D => Self::Enter,
            0x08 => Self::Backspace,
            0x1B => Self::Escape,
            0x09 => Self::Tab,
            0x26 => Self::Up,
            0x28 => Self::Down,
            0x25 => Self::Left,
            0x27 => Self::Right,
            0x21 => Self::PageUp,
            0x22 => Self::PageDown,
            0xDE => Self::SingleQuote,
            0xBD => Self::Minus,
            0xBB => Self::Equal,
            0xDB => Self::LeftBracket,
            0xDD => Self::RightBracket,
            0xBC => Self::Comma,
            0xBE => Self::Period,
            0xBA => Self::Semicolon,
            0xBF => Self::Slash,
            0xDC => Self::Backslash,
            0xC0 => Self::Grave,
            0x10 => Self::Shift,
            0xA0 => Self::LShift,
            0xA1 => Self::RShift,
            0x11 => Self::Ctrl,
            0xA2 => Self::LCtrl,
            0xA3 => Self::RCtrl,
            0x12 => Self::Alt,
            0xA4 => Self::LAlt,
            0xA5 => Self::RAlt,
            0x30..=0x39 => Self::Digit((vk - 0x30) as u8),
            0x60..=0x69 => Self::Numpad((vk - 0x60) as u8),
            0x6E => Self::NumpadDecimal,
            0x41..=0x5A => Self::Char(((vk - 0x41) as u8 + b'a') as char),
            0x70..=0x7B => Self::F((vk - 0x70 + 1) as u8),
            _ => match ch {
                Some(c) if !c.is_control() => Self::Char(c.to_ascii_lowercase()),
                _ => Self::Other(vk),
            },
        }
    }

    #[inline]
    pub fn as_modifier_key(&self) -> Option<ModifierKey> {
        match self {
            Self::Shift => Some(ModifierKey::Shift),
            Self::LShift => Some(ModifierKey::LShift),
            Self::RShift => Some(ModifierKey::RShift),
            Self::Ctrl => Some(ModifierKey::Ctrl),
            Self::LCtrl => Some(ModifierKey::LCtrl),
            Self::RCtrl => Some(ModifierKey::RCtrl),
            Self::Alt => Some(ModifierKey::Alt),
            Self::LAlt => Some(ModifierKey::LAlt),
            Self::RAlt => Some(ModifierKey::RAlt),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Modifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModifierKey {
    Shift,
    LShift,
    RShift,
    Ctrl,
    LCtrl,
    RCtrl,
    Alt,
    LAlt,
    RAlt,
}

impl ModifierKey {
    #[inline]
    pub fn matches_pressed(&self, pressed: ModifierKey) -> bool {
        match self {
            Self::Shift => matches!(pressed, Self::Shift | Self::LShift | Self::RShift),
            Self::LShift => matches!(pressed, Self::LShift | Self::Shift),
            Self::RShift => matches!(pressed, Self::RShift | Self::Shift),
            Self::Ctrl => matches!(pressed, Self::Ctrl | Self::LCtrl | Self::RCtrl),
            Self::LCtrl => matches!(pressed, Self::LCtrl | Self::Ctrl),
            Self::RCtrl => matches!(pressed, Self::RCtrl | Self::Ctrl),
            Self::Alt => matches!(pressed, Self::Alt | Self::LAlt | Self::RAlt),
            Self::LAlt => matches!(pressed, Self::LAlt | Self::Alt),
            Self::RAlt => matches!(pressed, Self::RAlt | Self::Alt),
        }
    }

    #[inline]
    pub fn family(&self) -> ModifierFamily {
        match self {
            Self::Shift | Self::LShift | Self::RShift => ModifierFamily::Shift,
            Self::Ctrl | Self::LCtrl | Self::RCtrl => ModifierFamily::Ctrl,
            Self::Alt | Self::LAlt | Self::RAlt => ModifierFamily::Alt,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModifierFamily {
    Shift,
    Ctrl,
    Alt,
}

/// Parsed representation of a shortcut string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShortcutSpec {
    /// Single tap of a modifier key (triggered on key-UP if no other key was pressed in between).
    LoneModifier(ModifierKey),
    /// Standard key combo (triggered on key-DOWN).
    Combo {
        ctrl: bool,
        alt: bool,
        shift: bool,
        key: KeyCode,
    },
}

impl ShortcutSpec {
    /// Parse a user-configured shortcut string (e.g. `"ctrl"`, `"lshift"`, `"ctrl+."`, `"ctrl+shift+f"`).
    /// Returns `None` for empty or invalid strings.
    pub fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return None;
        }
        let lower = trimmed.to_ascii_lowercase();
        let parts: Vec<&str> = lower
            .split('+')
            .map(|p| p.trim())
            .filter(|p| !p.is_empty())
            .collect();
        if parts.is_empty() {
            return None;
        }

        if parts.len() == 1 {
            if let Some(mk) = parse_modifier_token(parts[0]) {
                return Some(Self::LoneModifier(mk));
            }
            let key = parse_key_token(parts[0])?;
            return Some(Self::Combo {
                ctrl: false,
                alt: false,
                shift: false,
                key,
            });
        }

        let mut ctrl = false;
        let mut alt = false;
        let mut shift = false;
        let mut key: Option<KeyCode> = None;

        for (idx, part) in parts.iter().enumerate() {
            let is_last = idx + 1 == parts.len();
            match *part {
                "ctrl" | "control" | "lctrl" | "rctrl" => ctrl = true,
                "alt" | "menu" | "lalt" | "ralt" => alt = true,
                "shift" | "lshift" | "rshift" => shift = true,
                other if is_last => {
                    key = parse_key_token(other);
                }
                _ => return None,
            }
        }
        let key = key?;
        Some(Self::Combo {
            ctrl,
            alt,
            shift,
            key,
        })
    }

    #[inline]
    pub fn matches_combo(&self, key: KeyCode, mods: Modifiers) -> bool {
        match self {
            Self::Combo {
                ctrl,
                alt,
                shift,
                key: expected,
            } => *ctrl == mods.ctrl && *alt == mods.alt && *shift == mods.shift && *expected == key,
            Self::LoneModifier(_) => false,
        }
    }

    #[inline]
    pub fn matches_lone_modifier(&self, pressed: ModifierKey) -> bool {
        match self {
            Self::LoneModifier(expected) => expected.matches_pressed(pressed),
            Self::Combo { .. } => false,
        }
    }

    #[inline]
    pub fn uses_ctrl_or_alt_combo(&self) -> bool {
        matches!(self, Self::Combo { ctrl, alt, .. } if *ctrl || *alt)
    }
}

fn parse_modifier_token(tok: &str) -> Option<ModifierKey> {
    match tok {
        "shift" => Some(ModifierKey::Shift),
        "lshift" | "leftshift" => Some(ModifierKey::LShift),
        "rshift" | "rightshift" => Some(ModifierKey::RShift),
        "ctrl" | "control" => Some(ModifierKey::Ctrl),
        "lctrl" | "leftctrl" | "lcontrol" => Some(ModifierKey::LCtrl),
        "rctrl" | "rightctrl" | "rcontrol" => Some(ModifierKey::RCtrl),
        "alt" | "menu" => Some(ModifierKey::Alt),
        "lalt" | "leftalt" => Some(ModifierKey::LAlt),
        "ralt" | "rightalt" => Some(ModifierKey::RAlt),
        _ => None,
    }
}

fn parse_key_token(tok: &str) -> Option<KeyCode> {
    match tok {
        "space" => Some(KeyCode::Space),
        "enter" | "return" => Some(KeyCode::Enter),
        "backspace" => Some(KeyCode::Backspace),
        "esc" | "escape" => Some(KeyCode::Escape),
        "tab" => Some(KeyCode::Tab),
        "up" | "arrowup" => Some(KeyCode::Up),
        "down" | "arrowdown" => Some(KeyCode::Down),
        "left" | "arrowleft" => Some(KeyCode::Left),
        "right" | "arrowright" => Some(KeyCode::Right),
        "pageup" | "pgup" => Some(KeyCode::PageUp),
        "pagedown" | "pgdn" => Some(KeyCode::PageDown),
        "." | "period" => Some(KeyCode::Period),
        "," | "comma" => Some(KeyCode::Comma),
        ";" | "semicolon" => Some(KeyCode::Semicolon),
        "/" | "slash" => Some(KeyCode::Slash),
        "\\" | "backslash" => Some(KeyCode::Backslash),
        "'" | "quote" => Some(KeyCode::SingleQuote),
        "`" | "backquote" | "grave" => Some(KeyCode::Grave),
        "-" | "minus" => Some(KeyCode::Minus),
        "=" | "equal" => Some(KeyCode::Equal),
        "[" | "bracketleft" => Some(KeyCode::LeftBracket),
        "]" | "bracketright" => Some(KeyCode::RightBracket),
        _ => {
            if let Some(rest) = tok.strip_prefix('f') {
                if let Ok(num) = rest.parse::<u8>() {
                    if (1..=12).contains(&num) {
                        return Some(KeyCode::F(num));
                    }
                }
            }
            let mut chars = tok.chars();
            if let (Some(ch), None) = (chars.next(), chars.next()) {
                if ch.is_ascii_digit() {
                    return Some(KeyCode::Digit(ch as u8 - b'0'));
                }
                if ch.is_ascii_alphabetic() {
                    return Some(KeyCode::Char(ch.to_ascii_lowercase()));
                }
            }
            None
        }
    }
}

/// Actions triggerable by global shortcuts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutAction {
    ToggleInputMode,
    TogglePunctuationMode,
    ToggleScriptMode,
    OpenToolbox,
}

/// Stateful shortcut matcher with lone-modifier tap tracking and debounce (prevents double firing
/// when both TSF and low-level keyboard hooks observe the same modifier release).
#[derive(Debug, Default)]
pub struct ShortcutTracker {
    toggle_input: Option<ShortcutSpec>,
    toggle_punctuation: Option<ShortcutSpec>,
    toggle_script: Option<ShortcutSpec>,
    open_toolbox: Option<ShortcutSpec>,
    armed_modifier: Option<(ModifierKey, Instant)>,
    last_trigger: Option<(ShortcutAction, Instant)>,
}

impl ShortcutTracker {
    pub fn from_settings(settings: &ShortcutSettings) -> Self {
        let mut t = Self::default();
        t.update_settings(settings);
        t
    }

    pub fn update_settings(&mut self, settings: &ShortcutSettings) {
        self.toggle_input = ShortcutSpec::parse(&settings.toggle_input_mode);
        self.toggle_punctuation = ShortcutSpec::parse(&settings.toggle_punctuation_mode);
        self.toggle_script = ShortcutSpec::parse(&settings.toggle_script_mode);
        self.open_toolbox = ShortcutSpec::parse(&settings.open_toolbox);
        self.last_trigger = None;
    }

    /// True if any configured shortcut is a Ctrl/Alt key combination (lets frontends optimize
    /// away IPC for normal Ctrl+C/V when no Ctrl/Alt combo shortcut is bound).
    pub fn wants_ctrl_alt_combos(&self) -> bool {
        [
            &self.toggle_input,
            &self.toggle_punctuation,
            &self.toggle_script,
            &self.open_toolbox,
        ]
        .iter()
        .any(|s| s.as_ref().map(|spec| spec.uses_ctrl_or_alt_combo()).unwrap_or(false))
    }

    /// Clear any in-flight lone-modifier tap state (e.g. on focus loss or another non-modifier key).
    pub fn disarm_modifier(&mut self) {
        self.armed_modifier = None;
    }

    pub fn open_toolbox_unmodified_char(&self) -> Option<char> {
        match self.open_toolbox {
            Some(ShortcutSpec::Combo {
                ctrl: false,
                alt: false,
                shift: false,
                key: KeyCode::Char(c),
            }) => Some(c),
            _ => None,
        }
    }

    /// Observe a key event (`down == true` on press, `down == false` on release) and return the
    /// triggered `ShortcutAction`, if any.
    pub fn observe_key(
        &mut self,
        key: KeyCode,
        mods: Modifiers,
        down: bool,
    ) -> Option<ShortcutAction> {
        self.observe_key_with_policy(key, mods, down, true)
    }

    /// Same as `observe_key`, but lets `ZimeRuntime` gate unmodified single-letter `open_toolbox`
    /// bindings (e.g. `v`) so they only trigger while idle in Quanpin mode (never breaking Shuangpin
    /// or `lvse`/`nv`).
    pub fn observe_key_with_policy(
        &mut self,
        key: KeyCode,
        mods: Modifiers,
        down: bool,
        allow_unmodified_toolbox_char: bool,
    ) -> Option<ShortcutAction> {
        if let Some(mk) = key.as_modifier_key() {
            if down {
                let other_mod_held = match mk.family() {
                    ModifierFamily::Shift => mods.ctrl || mods.alt,
                    ModifierFamily::Ctrl => mods.shift || mods.alt,
                    ModifierFamily::Alt => mods.shift || mods.ctrl,
                };
                if other_mod_held {
                    self.armed_modifier = None;
                } else if self.armed_modifier.is_none() {
                    self.armed_modifier = Some((mk, Instant::now()));
                }
                return None;
            } else {
                let armed = self.armed_modifier.take();
                if let Some((armed_mk, down_at)) = armed {
                    if armed_mk.family() == mk.family()
                        && down_at.elapsed().as_millis() < 1500
                    {
                        return self.match_lone_modifier_debounced(armed_mk);
                    }
                }
                return None;
            }
        }

        // Any non-modifier key immediately cancels lone-modifier tap detection
        self.armed_modifier = None;

        if !down {
            return None;
        }

        // Check combo shortcuts on key-DOWN
        let matched = [
            (&self.open_toolbox, ShortcutAction::OpenToolbox),
            (&self.toggle_punctuation, ShortcutAction::TogglePunctuationMode),
            (&self.toggle_script, ShortcutAction::ToggleScriptMode),
            (&self.toggle_input, ShortcutAction::ToggleInputMode),
        ]
        .into_iter()
        .find_map(|(spec, action)| {
            if action == ShortcutAction::OpenToolbox
                && !allow_unmodified_toolbox_char
                && self.open_toolbox_unmodified_char().is_some()
            {
                return None;
            }
            spec.as_ref().filter(|s| s.matches_combo(key, mods)).map(|_| action)
        });
        matched.and_then(|action| self.accept_debounced(action))
    }

    /// Handle a standalone modifier tap reported directly by a fallback OS hook (e.g. `WH_KEYBOARD_LL`).
    pub fn observe_external_modifier_tap(&mut self, mk: ModifierKey) -> Option<ShortcutAction> {
        self.armed_modifier = None;
        self.match_lone_modifier_debounced(mk)
    }

    fn match_lone_modifier_debounced(&mut self, pressed: ModifierKey) -> Option<ShortcutAction> {
        let matched = [
            (&self.open_toolbox, ShortcutAction::OpenToolbox),
            (&self.toggle_punctuation, ShortcutAction::TogglePunctuationMode),
            (&self.toggle_script, ShortcutAction::ToggleScriptMode),
            (&self.toggle_input, ShortcutAction::ToggleInputMode),
        ]
        .into_iter()
        .find_map(|(spec, action)| {
            spec.as_ref()
                .filter(|s| s.matches_lone_modifier(pressed))
                .map(|_| action)
        });
        matched.and_then(|action| self.accept_debounced(action))
    }

    fn accept_debounced(&mut self, action: ShortcutAction) -> Option<ShortcutAction> {
        if let Some((prev_action, prev_at)) = self.last_trigger {
            if prev_action == action && prev_at.elapsed().as_millis() < 150 {
                return None;
            }
        }
        self.last_trigger = Some((action, Instant::now()));
        Some(action)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_shortcut_parse_and_match() {
        assert_eq!(ShortcutSpec::parse(""), None);
        assert_eq!(
            ShortcutSpec::parse("ctrl"),
            Some(ShortcutSpec::LoneModifier(ModifierKey::Ctrl))
        );
        assert_eq!(
            ShortcutSpec::parse("Ctrl+Shift+F"),
            Some(ShortcutSpec::Combo {
                ctrl: true,
                alt: false,
                shift: true,
                key: KeyCode::Char('f'),
            })
        );
        assert_eq!(
            ShortcutSpec::parse("ctrl+."),
            Some(ShortcutSpec::Combo {
                ctrl: true,
                alt: false,
                shift: false,
                key: KeyCode::Period,
            })
        );

        let settings = ShortcutSettings {
            toggle_input_mode: "shift".to_string(),
            toggle_punctuation_mode: "ctrl".to_string(),
            toggle_script_mode: "ctrl+shift+f".to_string(),
            open_toolbox: String::new(),
        };
        let mut tracker = ShortcutTracker::from_settings(&settings);
        assert!(tracker.wants_ctrl_alt_combos());

        // Lone Ctrl tap triggers TogglePunctuationMode
        assert_eq!(
            tracker.observe_key(
                KeyCode::LCtrl,
                Modifiers {
                    ctrl: true,
                    ..Default::default()
                },
                true
            ),
            None
        );
        assert_eq!(
            tracker.observe_key(KeyCode::LCtrl, Modifiers::default(), false),
            Some(ShortcutAction::TogglePunctuationMode)
        );
        // Debounce prevents duplicate firing within 150ms
        assert_eq!(tracker.observe_external_modifier_tap(ModifierKey::LCtrl), None);

        // Ctrl+Shift+F triggers ToggleScriptMode
        assert_eq!(
            tracker.observe_key(
                KeyCode::Char('f'),
                Modifiers {
                    ctrl: true,
                    shift: true,
                    alt: false,
                },
                true
            ),
            Some(ShortcutAction::ToggleScriptMode)
        );
    }
}
