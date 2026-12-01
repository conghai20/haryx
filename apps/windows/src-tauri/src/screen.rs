//! Terminal output as plain text: what a sign-in or `claude setup-token` run printed on its
//! pseudo-terminal, replayed on a screen so the text sits where a terminal would show it.

use crate::login::{COLUMNS, ROWS};

/// Terminal output → plain text, by replaying it on a screen: text lands at the cursor, and the
/// cursor moves a terminal would make are followed (CR, LF, backspace, tab; CSI `A` `B` `C` `D`
/// `G` `H` `f`; erase `K` and `J`). Claude Code's renderer places words with `CSI n G` rather than
/// spaces and redraws its spinner with `CSI 1 A`, and ConPTY repaints with `CSI row;col H`, so
/// merely dropping escape sequences runs words together. Everything else (colours, modes, OSC
/// hyperlinks, which keep their visible text) is dropped. Lines that are only a box frame (Claude
/// Code's input box, drawn the full terminal width) are left out.
pub fn clean(raw: &str) -> String {
    let chars: Vec<char> = raw.chars().collect();
    let mut screen = Screen::default();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        i += 1;
        match c {
            '\u{1b}' => i = screen.escape(&chars, i),
            '\r' => screen.col = 0,
            // A pty turns "\n" into "\r\n"; a bare one here also starts the line.
            '\n' => screen.down(1, true),
            '\u{8}' => screen.col = screen.col.saturating_sub(1),
            '\t' => screen.col = (screen.col / 8 + 1) * 8,
            c if c >= ' ' && c != '\u{7f}' => screen.put(c),
            _ => {}
        }
    }
    screen.text()
}

/// The lines written so far and the cursor. `top` is the line shown as the screen's first row,
/// which `CSI row;col H` counts from.
#[derive(Default)]
struct Screen {
    lines: Vec<Vec<char>>,
    row: usize,
    col: usize,
    top: usize,
}

impl Screen {
    fn line(&mut self) -> &mut Vec<char> {
        if self.lines.len() <= self.row {
            self.lines.resize(self.row + 1, Vec::new());
        }
        &mut self.lines[self.row]
    }

    fn put(&mut self, c: char) {
        let col = self.col;
        let line = self.line();
        if line.len() <= col {
            line.resize(col, ' ');
            line.push(c);
        } else {
            line[col] = c;
        }
        self.col = (col + 1).min(usize::from(COLUMNS) - 1);
    }

    fn down(&mut self, n: usize, line_start: bool) {
        self.row += n;
        if line_start {
            self.col = 0;
        }
        let rows = usize::from(ROWS);
        if self.row >= self.top + rows {
            self.top = self.row + 1 - rows;
        }
    }

    /// One escape sequence starting at `chars[i]` (just after ESC). Returns the index after it.
    fn escape(&mut self, chars: &[char], mut i: usize) -> usize {
        let Some(&kind) = chars.get(i) else {
            return i;
        };
        i += 1;
        match kind {
            '[' => {
                let start = i;
                while let Some(&c) = chars.get(i) {
                    i += 1;
                    if ('\u{40}'..='\u{7e}').contains(&c) {
                        let params: String = chars[start..i - 1].iter().collect();
                        self.csi(c, &params);
                        break;
                    }
                }
            }
            ']' => {
                while let Some(&c) = chars.get(i) {
                    i += 1;
                    if c == '\u{07}' {
                        break;
                    }
                    if c == '\u{1b}' {
                        i += 1;
                        break;
                    }
                }
            }
            _ => {}
        }
        i
    }

    fn csi(&mut self, final_char: char, params: &str) {
        if params.starts_with(['?', '>', '<', '=']) {
            return; // private modes: nothing drawn
        }
        let nums: Vec<usize> = params.split(';').map(|p| p.parse().unwrap_or(0)).collect();
        let arg = |k: usize| nums.get(k).copied().unwrap_or(0);
        let count = arg(0).max(1);
        let last_col = usize::from(COLUMNS) - 1;
        match final_char {
            'A' => self.row = self.row.saturating_sub(count).max(self.top),
            'B' => self.down(count, false),
            'C' => self.col = (self.col + count).min(last_col),
            'D' => self.col = self.col.saturating_sub(count),
            'G' => self.col = (count - 1).min(last_col),
            'H' | 'f' => {
                let row = self.top + arg(0).max(1) - 1;
                if row > self.row {
                    self.down(row - self.row, false);
                } else {
                    self.row = row;
                }
                self.col = (arg(1).max(1) - 1).min(last_col);
            }
            'K' => self.erase_line(arg(0)),
            'J' => {
                let (row, top) = (self.row, self.top);
                match arg(0) {
                    0 => {
                        self.erase_line(0);
                        self.lines.truncate(row + 1);
                    }
                    _ => self.lines.iter_mut().skip(top).for_each(Vec::clear),
                }
            }
            _ => {}
        }
    }

    /// `CSI K`: 0 erases to the end of the line, 1 to its start, 2 the whole line.
    fn erase_line(&mut self, mode: usize) {
        let col = self.col;
        let line = self.line();
        match mode {
            0 => line.truncate(col),
            1 => line.iter_mut().take(col + 1).for_each(|c| *c = ' '),
            _ => line.clear(),
        }
    }

    fn text(&self) -> String {
        let last = self.row.max(self.lines.len().saturating_sub(1));
        (0..=last)
            .map(|r| {
                self.lines
                    .get(r)
                    .map(|l| l.iter().collect())
                    .unwrap_or_default()
            })
            .filter(|line: &String| !is_box_frame(line))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// A line drawn only of box-drawing characters and spaces.
fn is_box_frame(line: &str) -> bool {
    line.chars().any(|c| ('\u{2500}'..='\u{257f}').contains(&c))
        && line
            .chars()
            .all(|c| c == ' ' || ('\u{2500}'..='\u{257f}').contains(&c))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pty_double_carriage_return_keeps_the_line() {
        assert_eq!(clean("visit:\r\r\nhttps://x\r\r\n"), "visit:\nhttps://x\n");
    }

    #[test]
    fn bare_carriage_return_overwrites_the_line() {
        assert_eq!(clean("one\nwait 1\rwait 2\r\n"), "one\nwait 2\n");
    }

    #[test]
    fn erases_to_the_end_of_the_line() {
        assert_eq!(clean("abcdef\r\u{1b}[3C\u{1b}[K\r\n"), "abc\n");
    }
}
