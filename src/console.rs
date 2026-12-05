use crate::hardware::Level;
use std::collections::VecDeque;

const MAX_LINES: usize = 400;

pub struct Line {
    pub time: String,
    pub level: Level,
    pub tag: String,
    pub text: String,
}

#[derive(Default)]
pub struct Console {
    pub lines: VecDeque<Line>,
    pub input: String,
    history: Vec<String>,
    cursor: usize,
}

impl Console {
    pub fn log(&mut self, level: Level, tag: &str, text: impl Into<String>) {
        if self.lines.len() >= MAX_LINES {
            self.lines.pop_front();
        }
        self.lines.push_back(Line {
            time: chrono::Local::now().format("%H:%M:%S").to_string(),
            level,
            tag: tag.to_string(),
            text: text.into(),
        });
    }

    /// Takes the typed command, recording it in history.
    pub fn take_input(&mut self) -> Option<String> {
        let cmd = std::mem::take(&mut self.input).trim().to_string();
        if cmd.is_empty() {
            return None;
        }
        if self.history.last() != Some(&cmd) {
            self.history.push(cmd.clone());
        }
        self.cursor = self.history.len();
        Some(cmd)
    }

    pub fn history_step(&mut self, back: bool) {
        if self.history.is_empty() {
            return;
        }
        if back {
            self.cursor = self.cursor.saturating_sub(1);
        } else {
            self.cursor = (self.cursor + 1).min(self.history.len());
        }
        self.input = self.history.get(self.cursor).cloned().unwrap_or_default();
    }
}
