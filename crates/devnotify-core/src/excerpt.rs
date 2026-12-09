//! Bounded in-memory failure excerpt ring buffer with ANSI escape stripping.

use std::collections::VecDeque;
use std::io;
use std::sync::Mutex;

use crate::runner::{OutputSink, OutputStream};

/// Maximum number of recent lines retained across stdout and stderr.
pub const FAILURE_EXCERPT_MAX_LINES: usize = 30;

/// Safety cap for a single unterminated line to keep memory bounded.
const MAX_PENDING_LINE_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum AnsiState {
    #[default]
    Ground,
    Escape,
    EscapeIntermediate,
    Csi,
    Osc,
    OscEscape,
}

#[derive(Debug, Default)]
struct StreamLineParser {
    state: AnsiState,
    current_line: Vec<u8>,
    cr_pending: bool,
}

impl StreamLineParser {
    fn push_bytes(&mut self, bytes: &[u8], out_lines: &mut Vec<String>) {
        for &byte in bytes {
            self.step(byte, out_lines);
        }
    }

    fn flush_pending(&mut self, out_lines: &mut Vec<String>) {
        if !self.current_line.is_empty() {
            out_lines.push(String::from_utf8_lossy(&self.current_line).into_owned());
            self.current_line.clear();
        }
        self.cr_pending = false;
        self.state = AnsiState::Ground;
    }

    fn step(&mut self, byte: u8, out_lines: &mut Vec<String>) {
        match self.state {
            AnsiState::Ground => self.step_ground(byte, out_lines),
            AnsiState::Escape => match byte {
                b'[' => self.state = AnsiState::Csi,
                b']' => self.state = AnsiState::Osc,
                0x20..=0x2F => self.state = AnsiState::EscapeIntermediate,
                0x1B => {}
                _ => self.state = AnsiState::Ground,
            },
            AnsiState::EscapeIntermediate => match byte {
                0x20..=0x2F => {}
                0x1B => self.state = AnsiState::Escape,
                _ => self.state = AnsiState::Ground,
            },
            AnsiState::Csi => match byte {
                0x20..=0x3F => {}
                0x1B => self.state = AnsiState::Escape,
                b'\n' => {
                    self.state = AnsiState::Ground;
                    self.step_ground(b'\n', out_lines);
                }
                0x40..=0x7E => self.state = AnsiState::Ground,
                _ => self.state = AnsiState::Ground,
            },
            AnsiState::Osc => match byte {
                0x07 => self.state = AnsiState::Ground,
                0x1B => self.state = AnsiState::OscEscape,
                b'\n' => {
                    self.state = AnsiState::Ground;
                    self.step_ground(b'\n', out_lines);
                }
                _ => {}
            },
            AnsiState::OscEscape => match byte {
                b'\\' => self.state = AnsiState::Ground,
                0x1B => {}
                b'\n' => {
                    self.state = AnsiState::Ground;
                    self.step_ground(b'\n', out_lines);
                }
                _ => self.state = AnsiState::Osc,
            },
        }
    }

    fn step_ground(&mut self, byte: u8, out_lines: &mut Vec<String>) {
        match byte {
            0x1B => self.state = AnsiState::Escape,
            b'\r' => self.cr_pending = true,
            b'\n' => {
                self.cr_pending = false;
                let line = String::from_utf8_lossy(&self.current_line).into_owned();
                self.current_line.clear();
                out_lines.push(line);
            }
            _ => {
                if self.cr_pending {
                    self.current_line.clear();
                    self.cr_pending = false;
                }
                if self.current_line.len() < MAX_PENDING_LINE_BYTES {
                    self.current_line.push(byte);
                }
            }
        }
    }
}

#[derive(Debug)]
struct BufferInner {
    max_lines: usize,
    lines: VecDeque<String>,
    stdout: StreamLineParser,
    stderr: StreamLineParser,
}

impl BufferInner {
    fn new(max_lines: usize) -> Self {
        Self {
            max_lines,
            lines: VecDeque::with_capacity(max_lines),
            stdout: StreamLineParser::default(),
            stderr: StreamLineParser::default(),
        }
    }

    fn push_line(&mut self, line: String) {
        if self.max_lines == 0 {
            return;
        }
        if self.lines.len() == self.max_lines {
            self.lines.pop_front();
        }
        self.lines.push_back(line);
    }

    fn push_chunk(&mut self, stream: OutputStream, bytes: &[u8]) {
        let mut completed = Vec::new();
        let parser = match stream {
            OutputStream::Stdout => &mut self.stdout,
            OutputStream::Stderr => &mut self.stderr,
        };
        parser.push_bytes(bytes, &mut completed);
        for line in completed {
            self.push_line(line);
        }
    }

    fn flush_trailing(&mut self) {
        let mut trailing = Vec::new();
        self.stdout.flush_pending(&mut trailing);
        self.stderr.flush_pending(&mut trailing);
        for line in trailing {
            self.push_line(line);
        }
    }
}

/// Bounded in-memory ring buffer retaining the most recent clean output lines
/// across both `stdout` and `stderr` for failed command runs.
#[derive(Debug)]
pub struct FailureExcerptBuffer {
    inner: Mutex<BufferInner>,
}

impl Default for FailureExcerptBuffer {
    fn default() -> Self {
        Self::new()
    }
}

impl FailureExcerptBuffer {
    /// Creates a ring buffer retaining up to [`FAILURE_EXCERPT_MAX_LINES`] lines.
    #[must_use]
    pub fn new() -> Self {
        Self::with_max_lines(FAILURE_EXCERPT_MAX_LINES)
    }

    /// Creates a ring buffer retaining at most `max_lines` lines.
    #[must_use]
    pub fn with_max_lines(max_lines: usize) -> Self {
        Self {
            inner: Mutex::new(BufferInner::new(max_lines)),
        }
    }

    /// Feeds a chunk from `stream`, stripping ANSI escape sequences and
    /// retaining completed lines in the ring buffer.
    pub fn push_chunk(&self, stream: OutputStream, bytes: &[u8]) {
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        inner.push_chunk(stream, bytes);
    }

    /// Finalizes pending partial lines and returns the retained excerpt only
    /// when `exit_code` is non-zero and at least one line was recorded.
    #[must_use]
    pub fn into_excerpt(self, exit_code: i32) -> Option<String> {
        if exit_code == 0 {
            return None;
        }
        let mut inner = self
            .inner
            .into_inner()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        inner.flush_trailing();
        if inner.lines.is_empty() {
            None
        } else {
            Some(inner.lines.make_contiguous().join("\n"))
        }
    }
}

impl OutputSink for FailureExcerptBuffer {
    fn write_chunk(&self, stream: OutputStream, bytes: &[u8]) -> io::Result<()> {
        self.push_chunk(stream, bytes);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_ansi_csi_osc_and_charset_sequences_including_split_chunks() {
        let buf = FailureExcerptBuffer::new();
        buf.push_chunk(
            OutputStream::Stdout,
            b"\x1b[31merror:\x1b[0m build \x1b(Bfailed\n",
        );
        // Split CSI sequence and OSC hyperlink across multiple chunks.
        buf.push_chunk(OutputStream::Stderr, b"see \x1b]8;;https://examp");
        buf.push_chunk(OutputStream::Stderr, b"le.com\x07link\x1b]8;;\x07 \x1b[1;");
        buf.push_chunk(OutputStream::Stderr, b"33mhere\x1b[0m\r\n");

        let excerpt = buf.into_excerpt(1).expect("nonzero exit returns excerpt");
        assert_eq!(excerpt, "error: build failed\nsee link here");
    }

    #[test]
    fn handles_carriage_return_progress_overwrites_and_trailing_line() {
        let buf = FailureExcerptBuffer::new();
        buf.push_chunk(
            OutputStream::Stdout,
            b"progress 10%\rprogress 100%\nfinal partial",
        );

        let excerpt = buf.into_excerpt(2).expect("nonzero exit returns excerpt");
        assert_eq!(excerpt, "progress 100%\nfinal partial");
    }

    #[test]
    fn preserves_utf8_bytes_containing_0x9b_continuation_byte() {
        let buf = FailureExcerptBuffer::new();
        // UTF-8 for "›" is [0xE2, 0x80, 0xBA], and "€" is [0xE2, 0x82, 0xAC],
        // and "»" / "›" / "ś" etc.; specifically "ś" or box char U+251B "┛" is [0xE2, 0x94, 0x9B].
        buf.push_chunk(OutputStream::Stdout, "step ┛ done\n".as_bytes());

        let excerpt = buf.into_excerpt(1).expect("nonzero exit returns excerpt");
        assert_eq!(excerpt, "step ┛ done");
    }

    #[test]
    fn overflow_retains_at_most_30_most_recent_lines_across_both_streams() {
        let buf = FailureExcerptBuffer::new();
        for i in 1..=50 {
            let stream = if i % 2 == 0 {
                OutputStream::Stderr
            } else {
                OutputStream::Stdout
            };
            buf.push_chunk(stream, format!("\x1b[32mline {i}\x1b[0m\n").as_bytes());
        }

        let excerpt = buf.into_excerpt(1).expect("nonzero exit returns excerpt");
        let lines: Vec<&str> = excerpt.lines().collect();
        assert_eq!(lines.len(), 30);
        assert_eq!(lines.first().copied(), Some("line 21"));
        assert_eq!(lines.last().copied(), Some("line 50"));
    }

    #[test]
    fn keeps_separate_partial_lines_per_stream_without_garbling() {
        let buf = FailureExcerptBuffer::new();
        buf.push_chunk(OutputStream::Stdout, b"out-part1 ");
        buf.push_chunk(OutputStream::Stderr, b"err-part1 ");
        buf.push_chunk(OutputStream::Stdout, b"out-part2\n");
        buf.push_chunk(OutputStream::Stderr, b"err-part2\n");

        let excerpt = buf.into_excerpt(1).expect("nonzero exit returns excerpt");
        assert_eq!(excerpt, "out-part1 out-part2\nerr-part1 err-part2");
    }

    #[test]
    fn returns_none_on_zero_exit_even_with_output() {
        let buf = FailureExcerptBuffer::new();
        buf.push_chunk(OutputStream::Stdout, b"hello\nworld\n");
        buf.push_chunk(OutputStream::Stderr, b"warning\n");

        assert_eq!(buf.into_excerpt(0), None);
    }
}
