//! A long-lived controller can outgrow the bounded backward scan in a single
//! turn. A v7 ID is only a search hint. Display only a real task_started
//! record with the exact turn ID and the same attribution as the tail reader.
use super::{File, Read, Seek, SeekFrom, State, Tail, Value};
use memchr::memmem::find;
use std::io;

fn hint(turn: &str) -> Option<i64> {
    let b = turn.as_bytes();
    if b.len() != 36
        || b[14] != b'7'
        || !matches!(b[19], b'8' | b'9' | b'a' | b'b' | b'A' | b'B')
        || !b.iter().enumerate().all(|(k, c)| {
            if matches!(k, 8 | 13 | 18 | 23) {
                *c == b'-'
            } else {
                c.is_ascii_hexdigit()
            }
        })
    {
        return None;
    }
    let high = i64::from_str_radix(&turn[0..8], 16).ok()?;
    let low = i64::from_str_radix(&turn[9..13], 16).ok()?;
    Some((high << 16) | low)
}
fn timestamp(bytes: &[u8]) -> Option<i64> {
    const PREFIX: &[u8] = b"\n{\"timestamp\":\"";
    let i = find(bytes, PREFIX)? + PREFIX.len();
    let at = bytes.get(i..)?;
    let n = memchr::memchr(b'"', &at[..at.len().min(48)])?;
    chrono::DateTime::parse_from_rfc3339(std::str::from_utf8(&at[..n]).ok()?)
        .ok()
        .map(|v| v.timestamp_millis())
}
impl Tail {
    fn window(
        &mut self,
        file: &mut File,
        offset: u64,
        n: usize,
        buf: &mut Vec<u8>,
    ) -> io::Result<()> {
        file.seek(SeekFrom::Start(offset))?;
        buf.resize(n, 0);
        file.read_exact(buf)?;
        #[cfg(test)]
        {
            self.bytes += n as u64;
        }
        Ok(())
    }
    pub(super) fn find_turn_start(&mut self, file: &mut File, end: u64) -> io::Result<bool> {
        let Some(target) = hint(&self.turn) else {
            return Ok(false);
        };
        let mut buf = Vec::new();
        let (mut left, mut right) = (0, end);
        const SAMPLE: u64 = 32 * 1024;
        const PAD: u64 = 256 * 1024;
        for _ in 0..18 {
            if right - left <= PAD {
                break;
            }
            // All three quarter points can land inside different multi-MiB
            // images. Probe the gaps between them, keeping a bounded search.
            let mut advanced = false;
            for k in [8, 4, 12, 6, 10, 2, 14, 7, 9, 5, 11, 3, 13, 1, 15] {
                let offset = left + (right - left) / 16 * k;
                self.window(file, offset, SAMPLE.min(right - offset) as usize, &mut buf)?;
                let Some(at) = timestamp(&buf) else { continue };
                if at < target {
                    left = offset;
                } else {
                    right = offset;
                }
                advanced = true;
                break;
            }
            if !advanced {
                break;
            }
        }
        if right - left > 6 * 1024 * 1024 {
            return Ok(false);
        }
        let offset = left.saturating_sub(PAD);
        let n = (right.saturating_add(PAD).min(end.saturating_add(8192)) - offset) as usize;
        self.window(file, offset, n, &mut buf)?;
        for i in memchr::memmem::find_iter(&buf, b"\"task_started\"") {
            let base = i.saturating_sub(8192);
            let start = memchr::memrchr(b'\n', &buf[base..i]).map_or(base, |v| v + 1 + base);
            let Some(n) = memchr::memchr(b'\n', &buf[i..buf.len().min(i + 8192)]) else {
                continue;
            };
            let line = &buf[start..i + n];
            if line.len() > 8192
                || !line.starts_with(b"{")
                || find(line, self.turn.as_bytes()).is_none()
            {
                continue;
            }
            let Ok(record) = serde_json::from_slice::<Value>(line) else {
                continue;
            };
            let p = &record["payload"];
            if record["type"] != "event_msg"
                || p["type"] != "task_started"
                || p["turn_id"] != self.turn
                || (!self.member.queen
                    && !self.member.independent()
                    && p["turn_attribution"]["parent_turn_id"].is_null())
            {
                continue;
            }
            let Some(start) = p["started_at"].as_i64().filter(|t| *t > 0) else {
                continue;
            };
            self.member.start = start;
            if self.member.state == State::Unknown {
                self.member.state = State::Working;
            }
            return Ok(true);
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    #[test]
    fn an_id_is_only_a_hint_and_a_foreign_start_cannot_set_the_clock() -> io::Result<()> {
        let ms = 1_798_231_794_473i64;
        let turn = format!(
            "{:08x}-{:04x}-7000-8000-000000000012",
            ms >> 16,
            ms & 0xffff
        );
        assert_eq!(hint(&turn), Some(ms));
        assert!(hint("no turn id").is_none());
        assert!(hint(&turn.replace("-7000", "-4000")).is_none());
        let path = std::env::temp_dir().join(format!("mf-start-{}.jsonl", std::process::id()));
        let mut f = File::options()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&path)?;
        let line = |delta: i64| {
            format!(
                "{{\"timestamp\":\"{}\",\"type\":\"event_msg\",\"payload\":{{\"type\":\"token_count\"}}}}\n",
                chrono::DateTime::from_timestamp_millis(ms + delta)
                    .unwrap()
                    .to_rfc3339()
            )
        };
        let block = line(-10_000).repeat(9000);
        f.write_all(block.as_bytes())?;
        let event = serde_json::json!({"type":"event_msg","payload":{"type":"task_started","turn_id":turn,"started_at":ms/1000+2}});
        writeln!(f, "{event}")?;
        let block = line(20_000).repeat(50_000);
        f.write_all(block.as_bytes())?;
        let end = f.stream_position()? - super::super::WINDOW;
        let mut t = Tail {
            turn: turn.clone(),
            ..Tail::default()
        };
        assert!(
            !t.find_turn_start(&mut f, end)?,
            "ordinary worker requires attribution"
        );
        t.member.queen = true;
        t.turn = turn.replace("0012", "0011");
        assert!(!t.find_turn_start(&mut f, end)?);
        assert_eq!(t.member.start, 0);
        t.turn = turn;
        t.bytes = 0;
        assert!(t.find_turn_start(&mut f, end)?);
        assert!(t.bytes <= 1024 * 1024);
        assert_eq!(t.member.start, ms / 1000 + 2);
        // The initial midpoint and both quarter points are buried in
        // very long payloads, just like a busy controller with screenshots.
        let attachment = vec![b'X'; 96 * 1024];
        for k in [1, 2, 3] {
            f.seek(SeekFrom::Start(end * k / 4 - 8 * 1024))?;
            f.write_all(&attachment)?;
        }
        t.member.start = 0;
        t.bytes = 0;
        assert!(t.find_turn_start(&mut f, end)?);
        assert_eq!(t.member.start, ms / 1000 + 2);
        assert!(t.bytes < 2 * 1024 * 1024);
        drop(f);
        std::fs::remove_file(path)
    }
}
