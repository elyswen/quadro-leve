use crate::core::*;
use std::{
    collections::{BTreeMap, VecDeque},
    ffi::{OsStr, OsString},
    fs::{self, File, OpenOptions},
    io, mem,
    os::windows::{
        ffi::OsStrExt,
        fs::{MetadataExt, OpenOptionsExt},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Child, Command},
    ptr,
    sync::mpsc,
    thread,
    time::Duration,
};
use windows_sys::Win32::{
    Storage::FileSystem::{MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH},
    System::{
        Performance::*,
        SystemInformation::{GetSystemDirectoryW, GlobalMemoryStatusEx, MEMORYSTATUSEX},
    },
    UI::{
        Input::KeyboardAndMouse::{
            RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
        },
        WindowsAndMessaging::{GetMessageW, MSG, WM_HOTKEY},
    },
};

fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain(Some(0)).collect()
}
pub fn data_dir() -> Res<PathBuf> {
    let root = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA não disponível.")?;
    let dir = PathBuf::from(root).join("QuadroLeve");
    fs::create_dir_all(&dir).map_err(err)?;
    Ok(dir)
}
pub fn lock(dir: &Path) -> Res<File> {
    OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .share_mode(0)
        .open(dir.join("instance.lock"))
        .map_err(|e| {
            format!(
                "Não foi possível bloquear a pasta. Feche outra instância do Quadro Leve. ({e})"
            )
        })
}
fn sys_path(rel: &str) -> PathBuf {
    let mut b = [0u16; 1024];
    let n = unsafe { GetSystemDirectoryW(b.as_mut_ptr(), b.len() as u32) } as usize;
    if n == 0 || n >= b.len() {
        return PathBuf::from(r"C:\Windows\System32").join(rel);
    }
    PathBuf::from(OsString::from_wide_range(&b[..n])).join(rel)
}
trait FromWideRange {
    fn from_wide_range(a: &[u16]) -> Self;
}
impl FromWideRange for OsString {
    fn from_wide_range(a: &[u16]) -> Self {
        std::os::windows::ffi::OsStringExt::from_wide(a)
    }
}
fn syscmd(rel: &str) -> Command {
    let mut c = Command::new(sys_path(rel));
    c.creation_flags(0x08000000);
    c
}
fn output(c: &mut Command) -> Res<String> {
    let o = c.output().map_err(err)?;
    if !o.status.success() {
        return Err(format!(
            "Windows retornou {}. {}",
            o.status,
            String::from_utf8_lossy(&o.stderr)
                .trim()
                .chars()
                .take(250)
                .collect::<String>()
        ));
    }
    Ok(String::from_utf8_lossy(&o.stdout).into_owned())
}
pub fn open_path(path: &Path) -> Res<()> {
    Command::new(sys_path(r"..\explorer.exe"))
        .arg(path)
        .spawn()
        .map(|_| ())
        .map_err(err)
}
pub fn open_system(mode: &str) -> Res<()> {
    let uri = match mode {
        "gpu" => "ms-settings:display-advancedgraphics",
        "startup" => "ms-settings:startupapps",
        "game" => "ms-settings:gaming-gamemode",
        "storage" => "ms-settings:storagesense",
        "focus" => "ms-settings:notifications",
        "tasks" => {
            return syscmd("mmc.exe")
                .arg(sys_path("taskschd.msc"))
                .spawn()
                .map(|_| ())
                .map_err(err)
        }
        "services" => {
            return syscmd("mmc.exe")
                .arg(sys_path("services.msc"))
                .spawn()
                .map(|_| ())
                .map_err(err)
        }
        _ => return Err("Área desconhecida.".into()),
    };
    open_path(Path::new(uri))
}
pub fn active() -> Res<String> {
    extract_guids(&output(syscmd("powercfg.exe").arg("/getactivescheme"))?)
        .into_iter()
        .next()
        .ok_or("Não identifiquei o plano ativo.".into())
}
pub fn plans() -> Res<Vec<(String, String)>> {
    Ok(output(syscmd("powercfg.exe").arg("/list"))?
        .lines()
        .filter_map(|line| {
            let id = extract_guids(line).into_iter().next()?;
            let name = line
                .split_once('(')
                .and_then(|(_, b)| b.rsplit_once(')'))
                .map(|(a, _)| a.trim())
                .filter(|s| !s.is_empty())
                .unwrap_or("Plano do Windows");
            Some((id, name.to_owned()))
        })
        .collect())
}
fn set_power(id: &str) -> Res<()> {
    if !guid(id) {
        return Err("Identificador de energia inválido.".into());
    }
    output(syscmd("powercfg.exe").args(["/setactive", id]))?;
    if active()?.eq_ignore_ascii_case(id) {
        Ok(())
    } else {
        Err("O Windows não confirmou o plano solicitado.".into())
    }
}
pub fn power_journal(dir: &Path) -> PathBuf {
    dir.join("sessao-energia.json")
}
pub fn restore_power(dir: &Path, release_conflict: bool) -> Res<String> {
    let p = power_journal(dir);
    let j: PowerUndo = read_json(&p)?;
    let decision = recovery(&j, &active()?);
    match decision {
        Recovery::Restore=>set_power(&j.previous)?,
        Recovery::AlreadyRestored=>{},
        Recovery::Conflict if !release_conflict=>return Err("O plano mudou fora do Quadro Leve. Não sobrescrevi. Você pode manter o plano atual e encerrar a recuperação.".into()),
        Recovery::Conflict=>{},
    }
    fs::remove_file(p).map_err(err)?;
    Ok(if decision == Recovery::Conflict {
        "Plano atual preservado."
    } else {
        "Plano anterior restaurado."
    }
    .into())
}
fn exe(p: &str) -> Res<PathBuf> {
    let path = PathBuf::from(p.trim().trim_matches('"'));
    if !path.is_absolute()
        || !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
        || !path.is_file()
    {
        return Err("Indique o caminho completo de um .exe existente.".into());
    }
    Ok(path)
}
pub fn launch(dir: &Path, p: &Profile) -> Res<Child> {
    let path = exe(&p.exe)?;
    if power_journal(dir).exists() {
        return Err("Resolva a restauração anterior primeiro.".into());
    }
    if !p.plan.is_empty() {
        if !plans()?.iter().any(|a| a.0 == p.plan) {
            return Err("Plano escolhido já não existe.".into());
        }
        let prior = active()?;
        if prior != p.plan {
            atomic_journal(
                &power_journal(dir),
                &PowerUndo {
                    previous: prior,
                    applied: p.plan.clone(),
                    game: p.name.clone(),
                    at: now(),
                },
            )?;
            if let Err(e) = set_power(&p.plan) {
                let _ = restore_power(dir, false);
                return Err(format!("{e} Confira a área de restauração."));
            }
        }
    }
    let mut c = Command::new(&path);
    if let Some(parent) = path.parent() {
        c.current_dir(parent);
    }
    match c.spawn() {
        Ok(c) => Ok(c),
        Err(e) => {
            if power_journal(dir).exists() {
                let _ = restore_power(dir, false);
            }
            Err(format!("Não consegui abrir o jogo: {e}."))
        }
    }
}

fn move_bytes(p: &Path, bytes: &[u8], replace: bool) -> Res<()> {
    let temp = p.with_file_name(format!(".quadro-leve-{}-{}.tmp", std::process::id(), now()));
    create(&temp, bytes)?;
    let flags = MOVEFILE_WRITE_THROUGH
        | if replace {
            MOVEFILE_REPLACE_EXISTING
        } else {
            0
        };
    let ok = unsafe { MoveFileExW(wide(&temp).as_ptr(), wide(p).as_ptr(), flags) };
    if ok == 0 {
        let e = io::Error::last_os_error();
        let _ = fs::remove_file(temp);
        return Err(err(e));
    }
    Ok(())
}
fn logged_replace(p: &Path, bytes: &[u8]) -> Res<()> {
    move_bytes(p, bytes, true)
}
fn atomic_journal<T: serde::Serialize>(p: &Path, value: &T) -> Res<()> {
    move_bytes(p, &serde_json::to_vec_pretty(value).map_err(err)?, false)
}
pub fn save_profiles(dir: &Path, data: &[Profile]) -> Res<()> {
    logged_replace(
        &dir.join("perfis.json"),
        &serde_json::to_vec_pretty(data).map_err(err)?,
    )
}
fn is_reparse(metadata: &fs::Metadata) -> bool {
    metadata.file_attributes() & 0x400 != 0
}
fn cfg_file(path: &str) -> Res<PathBuf> {
    let p = PathBuf::from(path.trim().trim_matches('"'));
    let m = fs::symlink_metadata(&p).map_err(err)?;
    if !p.is_absolute()
        || !p
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case("GameUserSettings.ini"))
        || !m.is_file()
        || is_reparse(&m)
    {
        return Err("Selecione o GameUserSettings.ini real, sem atalho ou link.".into());
    }
    let local =
        fs::canonicalize(std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA indisponível.")?)
            .map_err(err)?;
    let actual = fs::canonicalize(p).map_err(err)?;
    let scope = actual
        .strip_prefix(local)
        .map_err(|_| "Por segurança, use apenas configs do seu próprio LocalAppData.")?;
    if !scope
        .components()
        .any(|v| v.as_os_str().eq_ignore_ascii_case("Saved"))
        || !scope
            .components()
            .any(|v| v.as_os_str().eq_ignore_ascii_case("Config"))
    {
        return Err("O arquivo precisa estar dentro de Saved/Config do jogo.".into());
    }
    Ok(actual)
}
pub fn preview_cfg(path: &str, quality: u8, scale: u8, cap: u16) -> Res<GraphicsUndo> {
    let file = cfg_file(path)?;
    let before = String::from_utf8(limited(&file, 2 * 1024 * 1024)?)
        .map_err(|_| "INI fora do formato UTF-8.")?;
    let after = ini_preview(&before, quality, scale, cap)?;
    if before == after {
        return Err("O INI já tem esses valores.".into());
    }
    Ok(GraphicsUndo {
        file,
        before,
        after,
        at: now(),
    })
}
pub fn graphics_journal(dir: &Path) -> PathBuf {
    dir.join("restaurar-graficos.json")
}
pub fn apply_cfg(dir: &Path, g: &GraphicsUndo) -> Res<()> {
    let path = cfg_file(&g.file.to_string_lossy())?;
    if limited(&path, 2 * 1024 * 1024)? != g.before.as_bytes() {
        return Err("O jogo alterou o INI. Gere uma nova prévia.".into());
    }
    atomic_journal(&graphics_journal(dir), g)?;
    logged_replace(&path, g.after.as_bytes())
}
pub fn undo_cfg(dir: &Path) -> Res<()> {
    let log = graphics_journal(dir);
    let g: GraphicsUndo = read_json(&log)?;
    let path = cfg_file(&g.file.to_string_lossy())?;
    let current = limited(&path, 2 * 1024 * 1024)?;
    if current == g.after.as_bytes() {
        logged_replace(&path, g.before.as_bytes())?;
    } else if current != g.before.as_bytes() {
        return Err("O INI mudou depois do ajuste. Não sobrescrevi. O backup original continua na pasta do app.".into());
    }
    fs::remove_file(log).map_err(err)
}
pub fn commit_cfg(dir: &Path) -> Res<PathBuf> {
    let name = format!("backup-graficos-{}.json", now());
    let at = dir.join(name);
    if at.exists() {
        return Err("Já existe backup com este nome. Aguarde um segundo.".into());
    }
    fs::rename(graphics_journal(dir), &at).map_err(err)?;
    Ok(at)
}

const MORE: u32 = 0x800007d2;
struct Counters {
    q: isize,
    cpu: isize,
    disk: isize,
    gpu: isize,
}
impl Counters {
    fn new() -> Self {
        let mut q = 0;
        unsafe {
            PdhOpenQueryW(ptr::null(), 0, &mut q);
        }
        let add = |s: &str| {
            let mut h = 0;
            if q != 0 && unsafe { PdhAddEnglishCounterW(q, wide(s).as_ptr(), 0, &mut h) } == 0 {
                h
            } else {
                0
            }
        };
        let cpu = add(r"\Processor(_Total)\% Processor Time");
        let disk = add(r"\PhysicalDisk(_Total)\% Idle Time");
        let gpu = add(r"\GPU Engine(*)\Utilization Percentage");
        Self { q, cpu, disk, gpu }
    }
    fn single(h: isize) -> Option<f64> {
        if h == 0 {
            return None;
        }
        let mut x: PDH_FMT_COUNTERVALUE = unsafe { mem::zeroed() };
        if unsafe { PdhGetFormattedCounterValue(h, PDH_FMT_DOUBLE, ptr::null_mut(), &mut x) } != 0
            || x.CStatus > 1
        {
            return None;
        }
        let n = unsafe { x.Anonymous.doubleValue };
        n.is_finite().then_some(n.clamp(0.0, 100.0))
    }
    fn gpu(&self) -> Option<(f64, String)> {
        let mut size = 0;
        let mut count = 0;
        if self.gpu == 0 {
            return None;
        }
        if unsafe {
            PdhGetFormattedCounterArrayW(
                self.gpu,
                PDH_FMT_DOUBLE,
                &mut size,
                &mut count,
                ptr::null_mut(),
            )
        } != MORE
            || size > 1_048_576
            || size == 0
        {
            return None;
        }
        let mut mem = vec![0u64; (size as usize).div_ceil(8)];
        let data = mem.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
        if unsafe {
            PdhGetFormattedCounterArrayW(self.gpu, PDH_FMT_DOUBLE, &mut size, &mut count, data)
        } != 0
            || count as usize > mem.len() * 8 / mem::size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>()
        {
            return None;
        }
        let mut best: Option<(f64, String)> = None;
        for x in unsafe { std::slice::from_raw_parts(data, count as usize) } {
            if x.FmtValue.CStatus > 1 || x.szName.is_null() {
                continue;
            }
            let base = mem.as_ptr() as usize;
            let start = x.szName as usize;
            if start < base || start >= base + mem.len() * 8 || start % 2 != 0 {
                continue;
            }
            let wide =
                unsafe { std::slice::from_raw_parts(x.szName, (base + mem.len() * 8 - start) / 2) };
            let name = String::from_utf16_lossy(
                &wide[..wide
                    .iter()
                    .position(|x| *x == 0)
                    .unwrap_or(wide.len())
                    .min(512)],
            );
            if !name.to_ascii_lowercase().contains("engtype_3d") {
                continue;
            }
            let n = unsafe { x.FmtValue.Anonymous.doubleValue };
            if n.is_finite() && n >= 0.0 && best.as_ref().is_none_or(|(v, _)| n > *v) {
                let pid = name.split('_').nth(1).unwrap_or("?");
                best = Some((n.clamp(0.0, 100.0), format!("PID {pid}")));
            }
        }
        best
    }
    fn sample(&self) -> Sample {
        let okay = self.q != 0 && unsafe { PdhCollectQueryData(self.q) } == 0;
        let mut m: MEMORYSTATUSEX = unsafe { mem::zeroed() };
        m.dwLength = mem::size_of::<MEMORYSTATUSEX>() as u32;
        let (gpu, label) = if okay {
            self.gpu()
                .map(|(v, n)| (Some(v), Some(n)))
                .unwrap_or_default()
        } else {
            (None, None)
        };
        Sample {
            unix: now(),
            cpu: if okay { Self::single(self.cpu) } else { None },
            disk: if okay {
                Self::single(self.disk).map(|idle| 100.0 - idle)
            } else {
                None
            },
            ram: (unsafe { GlobalMemoryStatusEx(&mut m) } != 0).then_some(m.dwMemoryLoad as f64),
            gpu,
            gpu_engine: label,
        }
    }
}
impl Drop for Counters {
    fn drop(&mut self) {
        if self.q != 0 {
            unsafe {
                PdhCloseQuery(self.q);
            }
        }
    }
}
pub enum Tick {
    Sample(Sample),
    Mark,
    HotkeyUnavailable,
}
pub fn telemetry() -> mpsc::Receiver<Tick> {
    let (tx, rx) = mpsc::channel();
    let t = tx.clone();
    thread::spawn(move || {
        let counters = Counters::new();
        loop {
            if t.send(Tick::Sample(counters.sample())).is_err() {
                break;
            }
            thread::sleep(Duration::from_secs(1));
        }
    });
    thread::spawn(move || unsafe {
        if RegisterHotKey(
            ptr::null_mut(),
            1,
            MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
            0x78,
        ) == 0
        {
            let _ = tx.send(Tick::HotkeyUnavailable);
            return;
        }
        let mut m: MSG = mem::zeroed();
        while GetMessageW(&mut m, ptr::null_mut(), 0, 0) > 0 {
            if m.message == WM_HOTKEY && tx.send(Tick::Mark).is_err() {
                break;
            }
        }
        UnregisterHotKey(ptr::null_mut(), 1);
    });
    rx
}
pub fn save_capture(dir: &Path, q: &VecDeque<Sample>) -> Res<PathBuf> {
    if q.is_empty() {
        return Err("Aguarde as primeiras amostras.".into());
    }
    let p = dir.join(format!("travada-{}.json", now()));
    create_json(&p, q)?;
    Ok(p)
}

pub fn inventory(tab: &str) -> Res<String> {
    const START:&str="Get-CimInstance Win32_StartupCommand -ErrorAction Stop | Select-Object Name,Location,Command | Format-List";
    const TASKS:&str="Get-ScheduledTask -ErrorAction Stop | Select-Object -First 250 TaskName,TaskPath,State | Format-Table -AutoSize";
    const SERVICES:&str="Get-CimInstance Win32_Service -ErrorAction Stop | Select-Object Name,State,StartMode,DisplayName | Format-Table -AutoSize";
    const PROCS:&str="Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -ErrorAction Stop | Where-Object {$_.Name -notin @('_Total','Idle')} | Sort-Object PercentProcessorTime -Descending | Select-Object -First 24 Name,IDProcess,PercentProcessorTime,@{n='RAM_MiB';e={[Math]::Round($_.WorkingSetPrivate / 1MB)}},IODataBytesPersec | Format-Table -AutoSize";
    let script = match tab {
        "startup" => START,
        "tasks" => TASKS,
        "services" => SERVICES,
        "process" => PROCS,
        _ => return Err("Inventário desconhecido.".into()),
    };
    let fixed = format!(
        "[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding; {}",
        script
    );
    let mut c = syscmd(r"WindowsPowerShell\v1.0\powershell.exe");
    // Comandos fixos. Nenhum texto do usuário é interpolado em PowerShell.
    output(c.args([
        "-NoLogo",
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        &fixed,
    ]))
}

#[derive(Debug)]
pub struct Storage {
    pub rows: Vec<(String, u64)>,
    pub total: u64,
    pub count: u64,
    pub skipped: u64,
    pub limited: bool,
}
pub fn storage(path: &str) -> Res<Storage> {
    let root = PathBuf::from(path.trim().trim_matches('"'));
    let m = fs::symlink_metadata(&root).map_err(err)?;
    if !root.is_absolute() || !m.is_dir() || is_reparse(&m) {
        return Err("Selecione uma pasta real e local.".into());
    }
    if root.to_string_lossy().starts_with(r"\\") {
        return Err("Compartilhamentos de rede não são varridos.".into());
    }
    let at = std::time::Instant::now();
    let mut todo = vec![(root, String::new(), 0)];
    let mut groups = BTreeMap::<String, u64>::new();
    let (mut total, mut seen, mut count, mut skipped, mut limited) =
        (0u64, 0u64, 0u64, 0u64, false);
    'walk: while let Some((p, bucket, depth)) = todo.pop() {
        let entries = match fs::read_dir(p) {
            Ok(x) => x,
            Err(_) => {
                skipped += 1;
                continue;
            }
        };
        for r in entries {
            seen += 1;
            if seen > 150_000 || at.elapsed() > Duration::from_secs(25) {
                limited = true;
                break 'walk;
            }
            let Ok(e) = r else {
                skipped += 1;
                continue;
            };
            let Ok(m) = fs::symlink_metadata(e.path()) else {
                skipped += 1;
                continue;
            };
            if is_reparse(&m) {
                skipped += 1;
                continue;
            }
            let group = if depth == 0 {
                e.file_name().to_string_lossy().into_owned()
            } else {
                bucket.clone()
            };
            if m.is_dir() {
                if depth < 64 {
                    todo.push((e.path(), group, depth + 1));
                } else {
                    skipped += 1;
                }
            } else if m.is_file() {
                let add = groups.entry(group).or_default();
                *add = add.saturating_add(m.len());
                total = total.saturating_add(m.len());
                count += 1;
            }
        }
    }
    let mut rows = groups.into_iter().collect::<Vec<_>>();
    rows.sort_by(|a, b| b.1.cmp(&a.1));
    rows.truncate(30);
    Ok(Storage {
        rows,
        total,
        count,
        skipped,
        limited,
    })
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Event {
    pub at: u64,
    pub action: String,
    pub detail: String,
}
pub fn history(dir: &Path) -> Vec<Event> {
    read_json(&dir.join("historico.json")).unwrap_or_default()
}
pub fn record(dir: &Path, action: &str, detail: &str) -> Res<()> {
    let mut list = history(dir);
    list.truncate(199);
    list.insert(
        0,
        Event {
            at: now(),
            action: action.into(),
            detail: detail.into(),
        },
    );
    logged_replace(
        &dir.join("historico.json"),
        &serde_json::to_vec_pretty(&list).map_err(err)?,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_lock_and_safe_replace() {
        let d =
            std::env::temp_dir().join(format!("quadro-testing-{}-{}", std::process::id(), now()));
        fs::create_dir(&d).unwrap();
        let lock_file = lock(&d).unwrap();
        assert!(lock(&d).is_err());
        save_profiles(&d, &[]).unwrap();
        save_profiles(
            &d,
            &[Profile {
                name: "Teste".into(),
                ..Profile::default()
            }],
        )
        .unwrap();
        let list: Vec<Profile> = read_json(&d.join("perfis.json")).unwrap();
        assert_eq!(list[0].name, "Teste");
        record(&d, "Teste", "Ajuste registrado").unwrap();
        assert_eq!(history(&d).len(), 1);
        drop(lock_file);
        assert!(lock(&d).is_ok());
        fs::remove_dir_all(&d).unwrap();
    }
    #[test]
    fn native_queries_read_only() {
        let s = Counters::new().sample();
        assert!(s.ram.is_some_and(|v| (0.0..=100.0).contains(&v)));
    }
}
