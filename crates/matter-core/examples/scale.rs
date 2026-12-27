//! Measures indexing and query times.
//!
//!   scale make <folder> <files>       writes generated files
//!   scale run <folder> <db> <seconds> indexes and reports, stopping after the time limit
use matter_core::{
    db::Connection,
    error::Result,
    graph::{self, GraphQuery},
    query::{self, ListQuery},
    settings::Pace,
    timeline::{self, TimelineQuery},
    Engine,
};
use std::{
    fs,
    path::Path,
    time::{Duration, Instant},
};

/// Small deterministic generator, so every run sees the same files.
struct Rng(u64);
impl Rng {
    fn next(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

fn word(i: usize) -> String {
    const S: [&str; 16] =
        ["ba", "ce", "di", "fo", "gu", "ha", "je", "ki", "lo", "mu", "na", "pe", "ri", "so", "tu", "ve"];
    format!("{}{}{}", S[i % 16], S[i / 16 % 16], S[i / 256 % 16])
}

fn make(dir: &Path, n: usize) {
    let mut r = Rng(0x9E37_79B9_7F4A_7C15);
    for i in 0..n {
        let (project, folder) = (i / 250, i / 25 % 10);
        let d = dir.join(format!("project-{project:03}")).join(format!("part-{folder}"));
        if i % 25 == 0 {
            fs::create_dir_all(&d).unwrap();
        }
        if i % 250 == 0 {
            fs::write(d.parent().unwrap().join("package.json"), format!("{{\"name\":\"project-{project}\"}}")).unwrap();
        }
        // Each project has its own vocabulary over words that everyone uses.
        let mut text = String::new();
        for k in 0..60 + r.next(300) {
            let w = if r.next(3) == 0 { word(project * 37 % 3500 + r.next(120)) } else { word(3600 + r.next(400)) };
            text.push_str(&w);
            text.push(if k % 12 == 11 { '\n' } else { ' ' });
        }
        let (ext, body) = match i % 10 {
            0..=3 => ("md", format!("# {}\n\n{text}\n", word(r.next(4000)))),
            4 | 5 => ("ts", format!("import {{ x }} from \"./file-{}\";\n// {text}\n", i - i % 10 + 5)),
            6 | 7 => ("txt", text),
            8 => ("csv", text.replace(' ', ",")),
            // One in ten is an exact copy of a common file.
            _ => ("json", format!("{{\"shared\":{}}}", i % 70)),
        };
        fs::write(d.join(format!("file-{i}.{ext}")), body).unwrap();
    }
}

fn time<T>(e: &Engine, f: impl Fn(&Connection) -> Result<T>) -> f64 {
    let t = Instant::now();
    e.db().read(|c| f(c)).unwrap();
    t.elapsed().as_secs_f64() * 1000.0
}

fn queries(e: &Engine, label: &str) {
    let text = |t: &str| ListQuery { text: t.into(), limit: 50, snippets: true, ..Default::default() };
    let some = e.db().read(|c| Ok(c.query_row("SELECT max(id) FROM objects WHERE kind = 'file'", [], |r| r.get(0))?));
    let id: i64 = some.unwrap_or(1);
    let all =
        TimelineQuery { from: 0, to: i64::MAX / 2, kinds: vec!["modified".into()], limit: 200, ..Default::default() };
    let rows = [
        ("overview", time(e, query::overview)),
        ("recent files", time(e, |c| query::list(c, &text("")))),
        ("word", time(e, |c| query::list(c, &text("bababa")))),
        ("common word", time(e, |c| query::list(c, &text("content:bahaha")))),
        ("prefix + type", time(e, |c| query::list(c, &text("ba type:md")))),
        ("details", time(e, |c| query::detail(c, id))),
        ("graph", time(e, |c| graph::overview(c, &GraphQuery { limit: 110, ..Default::default() }))),
        ("neighbours", time(e, |c| graph::neighbours(c, id, 24))),
        ("timeline days", time(e, |c| timeline::buckets(c, &all))),
        ("timeline list", time(e, |c| timeline::entries(c, &all))),
    ];
    let line: Vec<_> = rows.iter().map(|(n, ms)| format!("{n} {ms:.0}")).collect();
    println!("{label} (ms): {}", line.join(", "));
}

fn memory() -> String {
    let script = format!("[math]::Round((Get-Process -Id {}).PeakWorkingSet64/1MB)", std::process::id());
    let out = std::process::Command::new("powershell").args(["-NoProfile", "-Command", &script]).output();
    out.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned()).unwrap_or_default()
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let dir = Path::new(&a[2]);
    if a[1] == "make" {
        return make(dir, a[3].parse().unwrap());
    }
    let limit = Duration::from_secs(a[4].parse().unwrap());
    let worker = std::env::current_exe().unwrap().parent().unwrap().join("../matter-extract.exe");
    let e = Engine::open(Path::new(&a[3]), worker, |_| {}).unwrap();
    let mut s = e.settings();
    s.pace = Pace::Full;
    e.update_settings(s).unwrap();
    let start = Instant::now();
    // An interrupted measurement continues where it stopped.
    if e.db().read(query::overview).unwrap().places == 0 {
        e.add_root(dir).unwrap();
    }
    let mut state = String::new();
    let mut probe = Instant::now();
    loop {
        let st = e.status().unwrap();
        let now = format!("{:?}", st.state);
        if now != state {
            println!(
                "{:7.1} s  {now}, {} to read, {} to connect",
                start.elapsed().as_secs_f64(),
                st.queued,
                st.unconnected
            );
            state = now;
        }
        if probe.elapsed() > Duration::from_secs(20) {
            println!("{:7.1} s  {} to read, {} to connect", start.elapsed().as_secs_f64(), st.queued, st.unconnected);
            queries(&e, "         while busy");
            probe = Instant::now();
        }
        if e.wait_idle(Duration::from_millis(200)) || start.elapsed() > limit {
            break;
        }
    }
    let st = e.status().unwrap();
    println!(
        "{:7.1} s  finished: {}, {} failed",
        start.elapsed().as_secs_f64(),
        st.queued + st.unconnected == 0,
        st.failed
    );
    let o = e.db().read(query::overview).unwrap();
    println!("{} files, {} connections, {} places", o.files, o.connections, o.places);
    queries(&e, "first");
    queries(&e, "again");
    println!("peak memory {} MB, database {} MB", memory(), fs::metadata(&a[3]).unwrap().len() / 1_048_576);
}
