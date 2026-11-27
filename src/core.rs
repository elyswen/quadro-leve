#![cfg_attr(not(windows), allow(dead_code))]
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, VecDeque},
    fs::{File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

pub type Res<T> = Result<T, String>;
pub fn err(e: impl ToString) -> String {
    e.to_string()
}
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
pub fn create(path: &Path, bytes: &[u8]) -> Res<()> {
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(err)?;
    f.write_all(bytes).and_then(|_| f.sync_all()).map_err(err)
}
pub fn create_json<T: Serialize>(p: &Path, v: &T) -> Res<()> {
    create(p, &serde_json::to_vec_pretty(v).map_err(err)?)
}
pub fn read_json<T: serde::de::DeserializeOwned>(p: &Path) -> Res<T> {
    let b = limited(p, 16 * 1024 * 1024)?;
    serde_json::from_slice(&b).map_err(err)
}
pub fn limited(p: &Path, max: u64) -> Res<Vec<u8>> {
    use io::Read;
    let f = File::open(p).map_err(err)?;
    let m = f.metadata().map_err(err)?;
    if !m.is_file() || m.len() > max {
        return Err(format!(
            "Selecione um arquivo regular de até {} MiB.",
            max / 1048576
        ));
    }
    let mut b = Vec::new();
    f.take(max + 1).read_to_end(&mut b).map_err(err)?;
    if b.len() as u64 > max {
        return Err("O arquivo excede o limite.".into());
    }
    Ok(b)
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub name: String,
    pub exe: String,
    pub plan: String,
    pub checklist: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PowerUndo {
    pub previous: String,
    pub applied: String,
    pub game: String,
    pub at: u64,
}
#[derive(PartialEq, Debug)]
pub enum Recovery {
    Restore,
    AlreadyRestored,
    Conflict,
}
pub fn recovery(j: &PowerUndo, current: &str) -> Recovery {
    if current.eq_ignore_ascii_case(&j.previous) {
        Recovery::AlreadyRestored
    } else if current.eq_ignore_ascii_case(&j.applied) {
        Recovery::Restore
    } else {
        Recovery::Conflict
    }
}
pub fn guid(s: &str) -> bool {
    s.len() == 36
        && s.bytes().enumerate().all(|(i, c)| {
            if [8, 13, 18, 23].contains(&i) {
                c == b'-'
            } else {
                c.is_ascii_hexdigit()
            }
        })
}
pub fn extract_guids(s: &str) -> Vec<String> {
    s.split(|c: char| !(c.is_ascii_hexdigit() || c == '-'))
        .filter(|x| guid(x))
        .map(|s| s.to_ascii_lowercase())
        .collect()
}

#[derive(Clone, Default, Debug, Serialize)]
pub struct Sample {
    pub unix: u64,
    pub cpu: Option<f64>,
    pub ram: Option<f64>,
    pub disk: Option<f64>,
    pub gpu: Option<f64>,
    pub gpu_engine: Option<String>,
}
pub const WINDOW: usize = 65;
pub fn push(queue: &mut VecDeque<Sample>, s: Sample) {
    if queue.len() >= WINDOW {
        queue.pop_front();
    }
    queue.push_back(s);
}
pub fn suggestions(s: &Sample) -> Vec<&'static str> {
    let mut out = Vec::new();
    if s.ram.is_some_and(|v| v >= 90.0) {
        out.push(
            "RAM perto do limite. Compare a mesma cena com menos apps abertos ou texturas menores.",
        );
    }
    if s.gpu.is_some_and(|v| v >= 95.0) {
        out.push("Um motor 3D usou ≥95%. Verifique se é do jogo e teste resolução interna menor.");
    }
    if s.cpu.is_some_and(|v| v >= 90.0) {
        out.push("CPU total alta. Confira os processos mais pesados; reduzir sombras/distância pode ajudar.");
    }
    if s.disk.is_some_and(|v| v >= 90.0) {
        out.push("Disco ocupado. Verifique downloads e streaming de texturas; não interrompa trabalho em andamento.");
    }
    if out.is_empty() {
        out.push("Sem gargalo claro nesta amostra. Um único núcleo, VRAM, temperatura ou limite do jogo ainda podem pesar.");
    }
    out
}

fn csv_rows(input: &str, mut row: impl FnMut(&[String]) -> Res<()>) -> Res<()> {
    let mut field = String::new();
    let mut fields = Vec::new();
    let mut quoted = false;
    let mut chars = input.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    quoted = false;
                }
            } else {
                field.push(c);
            }
            continue;
        }
        match c {
            '"' if field.is_empty() => quoted = true,
            ',' => fields.push(std::mem::take(&mut field)),
            '\n' | '\r' => {
                if c == '\r' && chars.peek() == Some(&'\n') {
                    chars.next();
                }
                fields.push(std::mem::take(&mut field));
                if fields.iter().any(|s| !s.is_empty()) {
                    row(&fields)?;
                }
                fields.clear();
            }
            _ => field.push(c),
        }
    }
    if quoted {
        return Err("CSV incompleto: aspas abertas.".into());
    }
    if !fields.is_empty() || !field.is_empty() {
        fields.push(field);
        row(&fields)?;
    }
    Ok(())
}
#[derive(Clone, Debug)]
pub struct Benchmark {
    pub fps: f64,
    pub p99: f64,
    pub low: f64,
    pub spikes: usize,
    pub count: usize,
    pub seconds: f64,
    pub application: String,
    pub metric: String,
    pub other_rows: usize,
    pub stream: String,
    pub graph: Vec<f64>,
}
pub fn benchmark(s: &str, filter: &str) -> Res<Benchmark> {
    let mut headers: Option<(usize, Option<usize>, Option<usize>, Option<usize>)> = None;
    let mut metric = String::new();
    let mut groups: BTreeMap<(String, String, String), Vec<f64>> = BTreeMap::new();
    let mut count = 0;
    csv_rows(s, |row| {
        if headers.is_none() {
            let col = |name: &str| row.iter().position(|h| h.trim().eq_ignore_ascii_case(name));
            for m in [
                "MsBetweenPresents",
                "MsBetweenAppStart",
                "MsBetweenDisplayChange",
                "DisplayedTime",
            ] {
                if let Some(c) = col(m) {
                    metric = m.into();
                    headers = Some((
                        c,
                        col("Application"),
                        col("ProcessID"),
                        col("SwapChainAddress"),
                    ));
                    break;
                }
            }
            if headers.is_none() {
                return Err("CSV sem coluna de tempo de quadro reconhecida.".into());
            }
            return Ok(());
        }
        let (v, a, p, c) = headers.unwrap();
        let get = |ix: Option<usize>| ix.and_then(|i| row.get(i)).map(|x| x.trim()).unwrap_or("");
        let app = get(a).to_lowercase();
        let label = app.rsplit(['\\', '/']).next().unwrap_or("");
        if !filter.is_empty() && !label.eq_ignore_ascii_case(filter.trim()) {
            return Ok(());
        }
        if let Some(t) = row
            .get(v)
            .and_then(|r| r.trim().parse::<f64>().ok())
            .filter(|x| x.is_finite() && *x > 0.0 && *x <= 10_000.0)
        {
            let k = (label.to_string(), get(p).to_owned(), get(c).to_owned());
            if groups.len() > 2048 && !groups.contains_key(&k) {
                return Err("Muitas origens no CSV. Exporte somente o jogo.".into());
            }
            groups.entry(k).or_default().push(t);
            count += 1;
        }
        Ok(())
    })?;
    let mut groups = groups.into_iter().collect::<Vec<_>>();
    groups.sort_by(|a, b| b.1.len().cmp(&a.1.len()));
    if groups
        .get(1)
        .is_some_and(|b| b.1.len() * 2 >= groups[0].1.len())
    {
        return Err(
            "Fluxos concorrentes no CSV. Grave/exporte somente o processo e o fluxo do jogo."
                .into(),
        );
    }
    let ((app, pid, chain), frames) = groups
        .into_iter()
        .next()
        .ok_or("Nenhum tempo de quadro válido para o filtro.")?;
    if frames.len() < 30 {
        return Err("A captura precisa de pelo menos 30 intervalos válidos.".into());
    }
    let graph = frames
        .chunks(frames.len().div_ceil(250))
        .map(|x| x.iter().copied().fold(0.0, f64::max))
        .collect();
    let tot: f64 = frames.iter().sum();
    let n = frames.len();
    let spikes = frames.iter().filter(|&&x| x >= 50.0).count();
    let mut sorted = frames;
    sorted.sort_by(f64::total_cmp);
    let worst = &sorted[n - n.div_ceil(100)..];
    Ok(Benchmark {
        fps: n as f64 * 1000.0 / tot,
        p99: sorted[(n * 99).div_ceil(100) - 1],
        low: 1000.0 / (worst.iter().sum::<f64>() / worst.len() as f64),
        spikes,
        count: n,
        seconds: tot / 1000.0,
        application: app,
        metric,
        other_rows: count - n,
        stream: format!("PID {pid} / cadeia {chain}"),
        graph,
    })
}
pub fn comparable(a: &Benchmark, b: &Benchmark) -> bool {
    !a.application.is_empty() && a.application == b.application && a.metric == b.metric
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GraphicsUndo {
    pub file: PathBuf,
    pub before: String,
    pub after: String,
    pub at: u64,
}
pub fn ini_preview(before: &str, quality: u8, scale: u8, cap: u16) -> Res<String> {
    if quality > 3 || !(50..=100).contains(&scale) || !(30..=360).contains(&cap) {
        return Err("Valores gráficos fora do intervalo.".into());
    }
    if before.contains('\0') {
        return Err("Aceita só INI em UTF-8.".into());
    }
    let crlf = before.contains("\r\n");
    let nl = if crlf { "\r\n" } else { "\n" };
    let text = before.strip_prefix('\u{feff}').unwrap_or(before);
    let mut lines = text.lines().map(str::to_owned).collect::<Vec<_>>();
    let map = [
        ("sg.ResolutionQuality", scale),
        ("sg.ShadowQuality", quality),
        ("sg.TextureQuality", quality),
        ("sg.EffectsQuality", quality),
    ];
    fn set(lines: &mut Vec<String>, header: &str, entries: &[(&str, String)]) -> Res<()> {
        let starts = lines
            .iter()
            .enumerate()
            .filter(|(_, s)| s.trim().eq_ignore_ascii_case(header))
            .map(|(i, _)| i)
            .collect::<Vec<_>>();
        if starts.len() > 1 {
            return Err(format!("Seção repetida: {header}."));
        }
        let Some(&start) = starts.first() else {
            return Err(format!(
                "Seção {header} ausente. Abra o jogo e salve as opções primeiro."
            ));
        };
        let end = (start + 1..lines.len())
            .find(|&i| lines[i].trim_start().starts_with('['))
            .unwrap_or(lines.len());
        let mut append = Vec::new();
        for (k, v) in entries {
            let matches = (start + 1..end)
                .filter(|&i| {
                    lines[i]
                        .split_once('=')
                        .is_some_and(|(a, _)| a.trim().eq_ignore_ascii_case(k))
                })
                .collect::<Vec<_>>();
            if matches.len() > 1 {
                return Err(format!("Chave repetida: {k}."));
            }
            let new = format!("{k}={v}");
            if let Some(&i) = matches.first() {
                lines[i] = new;
            } else {
                append.push(new);
            }
        }
        lines.splice(end..end, append);
        Ok(())
    }
    set(
        &mut lines,
        "[ScalabilityGroups]",
        &map.map(|(k, v)| (k, v.to_string())),
    )?;
    set(
        &mut lines,
        "[/Script/Engine.GameUserSettings]",
        &[("FrameRateLimit", format!("{cap}.000000"))],
    )?;
    let mut out = lines.join(nl);
    if before.ends_with('\n') {
        out.push_str(nl);
    }
    if before.starts_with('\u{feff}') {
        out.insert(0, '\u{feff}');
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn undo_guard() {
        let j = PowerUndo {
            previous: "a".into(),
            applied: "b".into(),
            game: "".into(),
            at: 0,
        };
        assert_eq!(recovery(&j, "b"), Recovery::Restore);
        assert_eq!(recovery(&j, "A"), Recovery::AlreadyRestored);
        assert_eq!(recovery(&j, "x"), Recovery::Conflict);
    }
    #[test]
    fn validated_guids() {
        assert_eq!(
            extract_guids("Energia: 381B4222-F694-41F0-9685-FF5BB260DF2E (Equilibrado)"),
            ["381b4222-f694-41f0-9685-ff5bb260df2e"]
        );
        assert!(!guid("a;whoami"));
    }
    #[test]
    fn captures() {
        let mut s =
            String::from("\u{feff}Application,ProcessID,SwapChainAddress,MsBetweenPresents\r\n");
        for _ in 0..99 {
            s.push_str("\"a, jogo.exe\",10,0x1,10\n");
        }
        s.push_str("\"a, jogo.exe\",10,0x1,100\n");
        let b = benchmark(&s, "a, jogo.exe").unwrap();
        assert_eq!(b.count, 100);
        assert_eq!(b.low, 10.0);
        assert_eq!(b.spikes, 1);
        assert!(b.fps > 90.0);
        assert!(comparable(&b, &b));
        assert!(benchmark(&s, "other.exe").is_err());
    }
    #[test]
    fn rejects_mixed() {
        let s = format!(
            "Application,MsBetweenPresents\n{}{}",
            "foo.exe,10\n".repeat(30),
            "bar.exe,10\n".repeat(25)
        );
        assert!(benchmark(&s, "").is_err());
        assert_eq!(benchmark(&s, "foo.exe").unwrap().count, 30);
    }
    #[test]
    fn ini() {
        let s="\u{feff}[ScalabilityGroups]\r\nsg.ShadowQuality=3\r\n; keep\r\n[/Script/Engine.GameUserSettings]\r\nVSync=True\r\n";
        let o = ini_preview(s, 0, 65, 60).unwrap();
        assert!(o.starts_with('\u{feff}'));
        assert!(o.contains("sg.ShadowQuality=0\r\n; keep"));
        assert!(o.contains("VSync=True\r\n"));
        assert!(o.contains("FrameRateLimit=60.000000"));
        assert!(ini_preview("x", 0, 60, 60).is_err());
    }
    #[test]
    fn rolling() {
        let mut q = VecDeque::new();
        for i in 0..90 {
            push(
                &mut q,
                Sample {
                    unix: i,
                    ..Sample::default()
                },
            );
        }
        assert_eq!(q.len(), 65);
        assert_eq!(q.front().unwrap().unix, 25);
    }
    #[test]
    fn bounded_and_no_overwrite() {
        let p = std::env::temp_dir().join(format!("quadro-test-{}", std::process::id()));
        create(&p, b"first").unwrap();
        assert!(create(&p, b"overwrite").is_err());
        assert!(limited(&p, 3).is_err());
        assert_eq!(limited(&p, 10).unwrap(), b"first");
        std::fs::remove_file(&p).unwrap();
    }
}
