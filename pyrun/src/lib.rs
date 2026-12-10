//! Python 実行の機構 — **calc と writer が共に使う**(SEKKEI「操作の言葉を
//! 1本に」段A。2026-08-12 に calc/src/py.rs と ui::pyedit から純移動)。
//!
//! ここにあるのは「どう走らせるか」だけ: サンドボックス(Cage)・時間制限・
//! python の探索・plugins の走査・裏方の台本。**何を走らせるか**(UDF の組み
//! 立て・結果の適用・画面)は各アプリに残る。gpui も sheet も知らない —
//! だからこのクレートは WASM でも sidecar でも組める。
//!
//! 切り出しの前は同じ機構が3回書かれていた: calc/src/py.rs(全部)、
//! writer/src/py.rs(find_python — 2026-08-07 の .venv 探索の直しが
//! **入っていない**まま)、writer/src/doc.rs(生の bwrap — 時間制限も
//! Flatpak の分岐も無い)。**二重に書いた物は必ずずれる**の実物。

use std::path::PathBuf;

pub mod entry;

// ---- 設定の置き場 ----------------------------------------------------------

/// The directory for settings and backups. **`~/.config/officework`**.
///
/// # Why it lives here
///
/// When the decision about this location is spread around, it always drifts
/// apart (in fact, 9 places each wrote their own path). **Keep it in one
/// place.** pyrun is the bottom layer with no dependencies, and it is visible
/// from lang, face and every app, so it is a convenient home for this (an
/// exception to pyrun's own line, "wanting to add something here is a sign it
/// is not pyrun's job" — this is one path, not a dependency).
///
/// # How the name was corrected (2026-08-16)
///
/// The product was renamed from office to **officework** on 2026-08-08, but
/// the settings directory alone stayed at `~/.config/office` (the owner
/// noticed it). **We have not released yet, so the old name was moved rather
/// than kept.** Two ways to read the settings would make it unclear which one
/// is the real one.
///
/// # There is one definition (2026-08-30)
///
/// The language setting is read from the same `settings.toml`. If two places
/// read it, one of them looks somewhere else and the setting stops taking
/// effect. [`book::lang::settings_path`] decides the location.
pub fn config_dir() -> PathBuf {
    book::lang::settings_path()
        .parent()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

// ---- Where macros live ------------------------------------------------------
//
// Macros live in the binder (the document's folder), not under the home
// folder. See `entry` for how they are found and written
// (docs/sekkei/python-macro.ja.adoc, stage 1).

/// **利用者が足したパッケージ**の置き場。`<設定の置き場>/.venv`。
///
/// # なぜ同梱の Python に入れさせないか(2026-08-17)
///
/// 「matplotlib は同梱の python に pip で入れられる」と書いていたが、
/// **3つの配り方すべてで壊れる**と分かった:
///
/// - **macOS**: 署名済みの `.app` の中に後から `.so` を足すと**封が破れる**。
///   同じ日に公証を通したばかりで、正面から衝突していた
/// - **Linux(.deb)**: `/opt/officework` は root 所有。`sudo pip` になる
/// - **Windows**: 入るが、入れ物が更新・削除で `{app}\python` を丸ごと消す
///
/// だから**同梱の Python は読むだけの物**にして、足した物は利用者の側に置く。
/// マクロ(funcs / plugins)と同じ置き場なのは、**エディタの設定を要らなく
/// するため**(発注者 2026-08-17「仮想環境と同じ場所にしないと editor の
/// 設定が面倒」)— `~/.config/officework` を開けば、VS Code も PyCharm も
/// 隣の `.venv` を自分で見つける。綴りを `.venv` にしてあるのはそのため。
pub fn venv_dir() -> PathBuf {
    config_dir().join(".venv")
}

/// 利用者の venv の Python(**在るときだけ**)。無ければ None。
pub fn venv_python() -> Option<PathBuf> {
    let p = if cfg!(windows) {
        venv_dir().join("Scripts/python.exe")
    } else {
        venv_dir().join("bin/python3")
    };
    p.exists().then_some(p)
}

/// pip in the user's venv (the path shown in the guidance. **The path is
/// returned even when it does not exist**).
pub fn venv_pip() -> PathBuf {
    if cfg!(windows) {
        venv_dir().join("Scripts/pip.exe")
    } else {
        venv_dir().join("bin/pip")
    }
}

/// Whether the user's venv is **still working**.
///
/// A venv bakes the path of the Python it was created from into `pyvenv.cfg`,
/// so **it stops working when the app is reinstalled and that path changes**
/// (this happened once on 2026-08-14). If the baked-in target is gone, that is
/// the sign to create the venv again.
pub fn venv_broken() -> bool {
    let cfg = venv_dir().join("pyvenv.cfg");
    let Ok(s) = std::fs::read_to_string(&cfg) else {
        return venv_dir().exists(); // 中身はあるのに cfg が無い = 壊れている
    };
    let home = s
        .lines()
        .find_map(|l| l.strip_prefix("home").map(|r| r.trim_start_matches([' ', '=']).trim()));
    match home {
        Some(h) => !std::path::Path::new(h).exists(),
        None => true,
    }
}

/// 利用者の venv を用意する(**在れば何もしない**)。
///
/// 素の Python(同梱か機械の物)から `--system-site-packages` で作るので、
/// 同梱の標準ライブラリと `officework` はそのまま見えて、**足した物だけ**が
/// 利用者の側に載る。壊れていたら畳んで作り直す。
///
/// 返すのは出来上がった Python。作れなければ理由を返す(**黙って諦めない**)。
pub fn ensure_venv() -> Result<PathBuf, String> {
    if let Some(p) = venv_python() {
        if !venv_broken() {
            return Ok(p);
        }
        // The baked-in path is gone, so delete the venv and create it again
        let _ = std::fs::remove_dir_all(venv_dir());
    }
    let base = base_python();
    let out = std::process::Command::new(&base)
        .args(["-m", "venv", "--system-site-packages"])
        .arg(venv_dir())
        .output()
        .map_err(|e| format!("{} を起こせません: {e}", base.display()))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    venv_python().ok_or_else(|| "作った venv に python が居ません".to_string())
}

/// **Guidance on installing.** Prepares the user's venv and returns **a single
/// line they can type as it is**.
///
/// Saying only "please install it with pip" does not tell the user **which
/// pip** to use (a machine normally has several pythons). Here we give the
/// path as well.
///
/// This is called only at the moment we say "... is missing", so **no venv is
/// created for people who do not use Python**. When it could not be created we
/// say plain `pip`, because we do not want to show a path that will not work.
pub fn pip_hint(pkg: &str) -> String {
    match ensure_venv() {
        Ok(_) => format!("{} install {pkg}", venv_pip().display()),
        Err(_) => format!("pip install {pkg}"),
    }
}

/// A macro that is shown as a ribbon button (an `officework.ribbon` entry).
pub struct RibbonDecl {
    /// The entry name (the button runs this entry)
    pub name: String,
    /// The label of the button. **Not translated**: it is the user's own word
    pub label: String,
    /// The icon name (an icons slot). The caller falls back to a default
    pub icon: String,
    /// The ribbon tab to show it in (default "Plugins"; "マクロ" and "Macros" of older files lead there too)
    pub tab: String,
}

/// The ribbon buttons of the `officework.ribbon` entries. **Python does not
/// run**: the label, icon and tab are read as lines from the `.py` (running the
/// user's code to read a declaration would make "it runs only when pressed" a
/// lie).
///
/// The declaration is one plain Python dict, and it is optional now (the entry
/// itself is the declaration; without the dict the label is the entry name):
///
/// ```python
/// リボン = {"ラベル": "月次の締め", "アイコン": "py-list", "タブ": "Plugins"}
/// ```
///
/// The keys can be English (`ribbon` / `label` / `icon` / `tab`). The older
/// keys "札" "絵" "段" are still read (2026-08-21 renamed them; a `.py` that
/// was already written must not stop working).
pub fn ribbon_decls(found: &entry::Found) -> Vec<RibbonDecl> {
    found
        .group(entry::RIBBON)
        .map(|e| {
            let kv = e
                .file
                .as_ref()
                .and_then(|f| std::fs::read_to_string(f).ok())
                .and_then(|src| decl_dict(&src))
                .unwrap_or_default();
            let get = |names: &[&str]| {
                kv.iter().find(|(k, _)| names.contains(&k.as_str())).map(|(_, v)| v.clone())
            };
            RibbonDecl {
                label: get(&["ラベル", "label", "札"]).unwrap_or_else(|| e.name.clone()),
                icon: get(&["アイコン", "icon", "絵"]).unwrap_or_default(),
                tab: get(&["タブ", "tab", "段"]).unwrap_or_else(|| "Plugins".into()),
                name: e.name.clone(),
            }
        })
        .collect()
}

/// `リボン = { … }` の中の `"鍵": "値"` を拾う。**浅い読み手**で足りる —
/// 名乗りは1段の辞書で、入れ子も式も要らない(rpc.rs の JSON と同じ流儀。
/// 依存を増やさない)。見つからなければ `None`
fn decl_dict(src: &str) -> Option<Vec<(String, String)>> {
    let head = src.match_indices('{').find(|(i, _)| {
        let before = src[..*i].trim_end();
        before.strip_suffix('=').is_some_and(|b| {
            let b = b.trim_end();
            b.ends_with("リボン") || b.ends_with("ribbon")
        })
    })?;
    let rest = &src[head.0 + 1..];
    let end = rest.find('}')?;
    let body = &rest[..end];
    let mut out = Vec::new();
    let mut it = body.char_indices().peekable();
    let mut cur: Vec<String> = Vec::new();
    while let Some((i, ch)) = it.next() {
        if ch != '"' && ch != '\'' {
            continue;
        }
        let close = body[i + 1..].find(ch)?;
        cur.push(body[i + 1..i + 1 + close].to_string());
        // 閉じの引用符まで読み飛ばす(**+1 を忘れると閉じが次の開きになる**)
        while it.peek().is_some_and(|(j, _)| *j <= i + close + 1) {
            it.next();
        }
        if cur.len() == 2 {
            let v = cur.pop().unwrap();
            out.push((cur.pop().unwrap(), v));
        }
    }
    Some(out)
}

/// .py の中の `def 名前(` を並べる(先頭の桁のものだけ = 入れ子の def は数えない)。
pub fn def_names(src: &str) -> Vec<String> {
    src.lines()
        .filter_map(|l| l.strip_prefix("def "))
        .filter_map(|r| r.split_once('(').map(|(n, _)| n.trim().to_string()))
        .filter(|n| !n.starts_with('_'))
        .collect()
}

// ---- サンドボックス(Cage)---------------------------------------------------

/// サンドボックスの種類。**Flatpak の中では bwrap の入れ子が動かない**(ユーザー名前空間の
/// 入れ子が塞がれている)ので、そこでは公式の入れ子口 flatpak-spawn --sandbox
/// を使う。どちらも組めなければ None — 他所から来たかもしれないコードは
/// サンドボックスの外では実行しない(そう言う)。
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Cage {
    /// 素の Linux: /usr/bin/bwrap
    Bwrap,
    /// Flatpak の中: flatpak-spawn --sandbox(実機での実証はまだ —
    /// packaging/flatpak/README.md の実証項目を参照)
    Flatpak,
    /// サンドボックスが組めない
    None,
}

/// **サンドボックスが「利用者名前空間の制限」で止まったか**(2026-09-05)。
///
/// Ubuntu 24.04 から `kernel.apparmor_restrict_unprivileged_userns = 1` が
/// 既定です。**AppArmor のプロファイルを持たないプロセス**が作る利用者
/// 名前空間は権限を落とされ、bubblewrap は loopback を上げられません。
/// 端末やランチャーから起こしたアプリがちょうどそれに当たります。
///
/// bwrap の言い分そのままでは何のことか分からないので、画面はこれを見て
/// 言い換えます。**直し方は `.deb` が置くプロファイル**で、それが無い機械
/// (tar.gz で置いた・自分で組んだ)では手で置くことになります。
pub fn userns_blocked(stderr: &str) -> bool {
    (stderr.contains("RTM_NEWADDR") || stderr.contains("uid map") || stderr.contains("setting up uid map"))
        && stderr.contains("bwrap")
}

/// いまの環境で組めるサンドボックス。Flatpak の中かは /.flatpak-info で見分ける(公式の印)
pub fn cage_kind() -> Cage {
    if std::path::Path::new("/.flatpak-info").exists() {
        // flatpak-spawn は flatpak-xdg-utils の道具。Flatpak の runtime には居る
        if std::path::Path::new("/usr/bin/flatpak-spawn").exists() {
            Cage::Flatpak
        } else {
            Cage::None
        }
    } else if std::path::Path::new("/usr/bin/bwrap").exists() {
        Cage::Bwrap
    } else {
        Cage::None
    }
}

/// The work folder of one sandboxed run (the place the run reads and writes).
/// Flatpak's `--sandbox-expose` can only show folders under
/// `~/.var/app/$ID/sandbox`, so the place depends on the kind of sandbox.
///
/// Every call gives a new name (a counter that only goes up): the caller removes
/// the folder when its run is over, and two runs at the same time (two open
/// books) must not share one.
pub fn cage_work_dir(tag: &str) -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static RUN: AtomicU64 = AtomicU64::new(0);
    let name = format!("{tag}-{}-{}", std::process::id(), RUN.fetch_add(1, Ordering::Relaxed));
    match cage_kind() {
        Cage::Flatpak => {
            // XDG_DATA_HOME is ~/.var/app/$ID/data (set by Flatpak). The sandbox/
            // folder next to it is what flatpak-spawn can show
            let app = std::env::var_os("XDG_DATA_HOME")
                .map(PathBuf::from)
                .and_then(|d| d.parent().map(|p| p.to_path_buf()))
                .unwrap_or_else(std::env::temp_dir);
            app.join("sandbox").join(name)
        }
        _ => private_tmp().join(name),
    }
}

/// A temporary folder that only this process (and this user) can use.
///
/// It is created once per process under `std::env::temp_dir()` with a random
/// name (`officework-<16 hex chars>`) by a non-recursive create, so an entry
/// that somebody else planted with the same name makes the create fail instead
/// of being reused. On Unix the mode is 0700. If every attempt fails, this
/// falls back to `temp_dir()` itself so that nothing panics.
pub fn private_tmp() -> PathBuf {
    static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        let base = std::env::temp_dir();
        for _ in 0..8 {
            let mut b = [0u8; 8];
            if getrandom::fill(&mut b).is_err() {
                break;
            }
            let name: String = b.iter().map(|x| format!("{x:02x}")).collect();
            let p = base.join(format!("officework-{name}"));
            if create_private_dir(&p).is_ok() {
                return p;
            }
        }
        base
    })
    .clone()
}

/// Why [`write_agent_macro`] did not write.
#[derive(Debug)]
pub enum AgentMacroErr {
    /// A file with this name is already there and this process did not write it
    Exists,
    Io(std::io::Error),
}

/// Paths of the `.py` files that agent macros wrote in this process.
fn agent_macro_paths() -> &'static std::sync::Mutex<std::collections::HashSet<PathBuf>> {
    static SET: std::sync::OnceLock<std::sync::Mutex<std::collections::HashSet<PathBuf>>> =
        std::sync::OnceLock::new();
    SET.get_or_init(Default::default)
}

/// Writes the visible `.py` of an agent macro next to the document.
///
/// A file this process wrote earlier (the model fixing and re-running its own
/// macro) is overwritten. Any other existing entry is never touched: the file is
/// created with `create_new`, so a file of the user's (or a link) makes this
/// return [`AgentMacroErr::Exists`].
pub fn write_agent_macro(path: &std::path::Path, code: &[u8]) -> Result<(), AgentMacroErr> {
    use std::io::Write;
    let mine = agent_macro_paths().lock().unwrap_or_else(|e| e.into_inner()).contains(path);
    let r = if mine {
        std::fs::write(path, code)
    } else {
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .and_then(|mut f| f.write_all(code))
    };
    match r {
        Ok(()) => {
            agent_macro_paths().lock().unwrap_or_else(|e| e.into_inner()).insert(path.to_path_buf());
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(AgentMacroErr::Exists),
        Err(e) => Err(AgentMacroErr::Io(e)),
    }
}

/// Non-recursive create: fails when the path already exists.
fn create_private_dir(p: &std::path::Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new().mode(0o700).create(p)
    }
    #[cfg(not(unix))]
    {
        std::fs::create_dir(p)
    }
}

/// What the venv's `.pth` files point at (folders given as absolute paths).
///
/// `pip install -e` puts a `.pth` into site-packages while the real files stay
/// outside it (pysheet/ in this repository). The sandbox hides /home, so
/// showing only the venv is not enough for import to work. We look these up so
/// that the targets of the `.pth` can also be added to the read-only list
/// (ro_binds)
pub fn editable_paths(venv: &std::path::Path) -> Vec<PathBuf> {
    let mut v = Vec::new();
    let Ok(libs) = std::fs::read_dir(venv.join("lib")) else { return v };
    for py in libs.flatten() {
        let sp = py.path().join("site-packages");
        let Ok(entries) = std::fs::read_dir(&sp) else { continue };
        for e in entries.flatten() {
            if e.path().extension().is_none_or(|x| x != "pth") {
                continue;
            }
            let Ok(s) = std::fs::read_to_string(e.path()) else { continue };
            for line in s.lines() {
                let p = PathBuf::from(line.trim());
                if p.is_absolute() && p.is_dir() {
                    v.push(p);
                }
            }
        }
    }
    v
}

/// The places a sandbox must show for a macro of a binder (stage 1 of
/// docs/sekkei/python-macro.ja.adoc).
///
/// * read-only: the binder's `.venv` and the user's `.venv` with the folders
///   their `.pth` files point at, the folder of the Python in use, and the
///   folders in `PYTHONPATH`
/// * the binder itself: read-write when `write_binder` is set (a macro the user
///   pressed writes its output files there), read-only otherwise (a cell
///   function only computes a value)
///
/// Nothing wider than the binder is opened. The read-only places are listed in
/// `ro` and the binder in `rw`; [`caged_python_open`] mounts the read-write ones
/// first, so the binder's `.venv` stays read-only inside the writable binder.
pub fn binder_binds(
    py: &std::path::Path,
    binder: Option<&std::path::Path>,
    write_binder: bool,
) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let canon = |p: &std::path::Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let mut ro: Vec<PathBuf> = Vec::new();
    let mut rw: Vec<PathBuf> = Vec::new();
    let mut venvs: Vec<PathBuf> = Vec::new();
    if let Some(b) = binder {
        venvs.push(b.join(".venv"));
    }
    venvs.push(venv_dir());
    // The root of the Python that was found (the parent of bin) is a venv too
    // when it has a `lib`. A venv under the home folder is hidden by the
    // sandbox, so it is shown by name, and so are the folders its `.pth` points at
    if let Some(root) = py.parent().and_then(|b| b.parent()) {
        venvs.push(root.to_path_buf());
    }
    for v in venvs {
        if v.is_dir() {
            let v = canon(&v);
            ro.extend(editable_paths(&v));
            ro.push(v);
        }
    }
    if let Some(pp) = std::env::var_os("PYTHONPATH") {
        ro.extend(std::env::split_paths(&pp).filter_map(|p| std::fs::canonicalize(p).ok()));
    }
    if let Some(b) = binder.filter(|b| b.is_dir()) {
        if write_binder {
            rw.push(canon(b));
        } else {
            ro.push(canon(b));
        }
    }
    (ro, rw)
}

/// The Command for running a Python script of a binder **inside the sandbox**;
/// None when no sandbox can be built. An agent's automatic run needs this form
/// (code an AI wrote does not run outside the sandbox).
///
/// `extra_rw` is for places outside the binder that must be writable (the
/// socket folder of an app). The environment variable `OFFICEWORK_BINDER` tells
/// the script which folder its binder is.
pub fn binder_command_caged(
    py: &std::path::Path,
    dir: &std::path::Path,
    binder: Option<&std::path::Path>,
    write_binder: bool,
    extra_rw: &[PathBuf],
) -> Option<std::process::Command> {
    if !cage_works() {
        return None;
    }
    let (ro, mut rw) = binder_binds(py, binder, write_binder);
    rw.extend(extra_rw.iter().cloned());
    let mut c = caged_python_open(cage_kind(), py, dir, &ro, &rw, false)?;
    if let Some(b) = binder {
        c.env("OFFICEWORK_BINDER", b);
    }
    Some(c)
}

/// Like [`binder_command_caged`], but a plain Python where no sandbox can be
/// built (macOS, Windows, or a machine that forbids user namespaces): a macro
/// the user pressed in his own binder still runs there.
pub fn binder_command(
    py: &std::path::Path,
    dir: &std::path::Path,
    binder: Option<&std::path::Path>,
    write_binder: bool,
    extra_rw: &[PathBuf],
) -> std::process::Command {
    binder_command_caged(py, dir, binder, write_binder, extra_rw).unwrap_or_else(|| {
        let mut c = std::process::Command::new(py);
        if let Some(b) = binder {
            c.env("OFFICEWORK_BINDER", b);
        }
        c
    })
}

/// サンドボックスの中で Python を回す Command を組む。dir = cage_work_dir の作業場。
/// ro_binds = 読み取り専用で見せたい場所(.venv や .so の隣 — bwrap だけが使う。
/// Flatpak では /app と runtime が最初から見えている)。None = サンドボックスが組めない
pub fn caged_python(
    py: &std::path::Path,
    dir: &std::path::Path,
    ro_binds: &[PathBuf],
    allow_net: bool,
) -> Option<std::process::Command> {
    caged_python_with(cage_kind(), py, dir, ro_binds, allow_net)
}

/// サンドボックスの種類を外から差せる形(試験が引数の組みを確かめる)
pub fn caged_python_with(
    kind: Cage,
    py: &std::path::Path,
    dir: &std::path::Path,
    ro_binds: &[PathBuf],
    allow_net: bool,
) -> Option<std::process::Command> {
    caged_python_open(kind, py, dir, ro_binds, &[], allow_net)
}

/// 読み書きできる場所も見せる形。`rw_binds` は作業場のほかに書ける場所です。
///
/// 使うのは **calc のソケットの置き場**(`$XDG_RUNTIME_DIR/officework`)です。
/// 表のマクロは開いているブックをソケット越しに書きます。ソケットの置き場が
/// `/tmp` の下に落ちている機械では、`--tmpfs /tmp` で隠れて繋がらないので、
/// 置き場をそのまま見せます(bwrap だけ。Flatpak は `--sandbox-expose` の
/// 制限で見せられません)
pub fn caged_python_open(
    kind: Cage,
    py: &std::path::Path,
    dir: &std::path::Path,
    ro_binds: &[PathBuf],
    rw_binds: &[PathBuf],
    allow_net: bool,
) -> Option<std::process::Command> {
    match kind {
        Cage::Bwrap => {
            // サンドボックス: / は読み取り専用、ホームは空、書けるのは作業場だけ
            let mut c = std::process::Command::new("/usr/bin/bwrap");
            c.args(["--ro-bind", "/", "/", "--tmpfs", "/home", "--tmpfs", "/tmp"]);
            // The read-write places go first and the read-only ones after them,
            // so that a read-only place inside a read-write one (the binder's
            // .venv inside the binder) stays read-only: the later mount wins
            for p in rw_binds {
                if p.exists() {
                    c.arg("--bind").arg(p).arg(p);
                }
            }
            for p in ro_binds {
                if p.exists() {
                    c.arg("--ro-bind").arg(p).arg(p);
                }
            }
            c.arg("--bind").arg(dir).arg(dir);
            if !allow_net {
                c.arg("--unshare-net");
            }
            c.args([
                "--dev",
                "/dev",
                "--proc",
                "/proc",
                "--die-with-parent",
                "--new-session",
                "--setenv",
                "HOME",
                "/tmp",
                "--",
            ]);
            c.arg(py);
            Some(c)
        }
        Cage::Flatpak => {
            // 公式の入れ子: バスは切れ、ファイルは /app と runtime と
            // expose した作業場だけ。網は --no-network で閉じる
            let name = dir.file_name()?.to_string_lossy().to_string();
            let mut c = std::process::Command::new("flatpak-spawn");
            c.arg("--sandbox");
            c.arg(format!("--sandbox-expose={name}"));
            if !allow_net {
                c.arg("--no-network");
            }
            c.arg(py);
            Some(c)
        }
        Cage::None => None,
    }
}

/// サンドボックスが**本当に起動できるか**を一度だけ試して控える。
///
/// bwrap があっても、AppArmor がユーザー名前空間を禁じている機械
/// (Ubuntu 24.04 以降の既定 `kernel.apparmor_restrict_unprivileged_userns=1`
/// で、bwrap のプロファイルが無いとき)では `setting up uid map: Permission
/// denied` で落ちます。自分で置いたマクロは、その機械では普通の Python で
/// 走らせます(他所から来たコードの扱いは変えません — そちらは呼ぶ側が
/// `caged_python` の None と同じに断ります)
pub fn cage_works() -> bool {
    static WORKS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *WORKS.get_or_init(|| probe_cage(cage_kind()))
}

/// `cage_works` の中身(種類を差せる形)。`/bin/true` をサンドボックスの中で
/// 1回走らせて、終了できたかを見ます
pub fn probe_cage(kind: Cage) -> bool {
    if kind == Cage::None {
        return false;
    }
    let dir = std::env::temp_dir();
    let Some(mut c) =
        caged_python_open(kind, std::path::Path::new("/bin/true"), &dir, &[], &[], false)
    else {
        return false;
    };
    c.stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

// ---- 実行 -------------------------------------------------------------------

/// 実行が届かなかった理由。**文言はここでは作らない** — 画面の言葉(訳)は
/// アプリの領分なので、アプリが写す(calc/src/py.rs の包みがその場所)
#[derive(Debug)]
pub enum RunErr {
    /// 起動できない(python が無い等)
    Spawn(std::io::Error),
    /// 時間切れ(秒数)— 殺してある
    Timeout(u64),
    /// 待ち合わせの失敗
    Wait(String),
}

/// 子プロセスを時間制限つきで回す → (成功か, stdout, stderr)。
/// 出力は別スレッドで吸い出す(パイプが詰まっても try_wait が止まらない)。
/// 時間切れは殺して Err — サンドボックスの中の無限ループでアプリの手が塞がらない
pub fn run_with_timeout(
    cmd: &mut std::process::Command,
    secs: u64,
) -> Result<(bool, String, String), RunErr> {
    use std::io::Read;
    use std::process::Stdio;
    // Pass the certificate location (py_env). **Every run goes through here.**
    // The bundled Python bakes in the path of the machine it was built on, and
    // as it is, every https request fails (2026-08-14). Inside the sandbox /etc
    // is still visible read-only
    for (k, v) in py_env() {
        cmd.env(k, v);
    }
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(RunErr::Spawn)?;
    let mut so = child.stdout.take();
    let mut se = child.stderr.take();
    let th_o = std::thread::spawn(move || {
        let mut s = String::new();
        if let Some(r) = so.as_mut() {
            let _ = r.read_to_string(&mut s);
        }
        s
    });
    let th_e = std::thread::spawn(move || {
        let mut s = String::new();
        if let Some(r) = se.as_mut() {
            let _ = r.read_to_string(&mut s);
        }
        s
    });
    let start = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(st)) => {
                let out = th_o.join().unwrap_or_default();
                let err = th_e.join().unwrap_or_default();
                return Ok((st.success(), out, err));
            }
            Ok(None) => {
                if start.elapsed().as_secs() >= secs {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = th_o.join();
                    let _ = th_e.join();
                    return Err(RunErr::Timeout(secs));
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            Err(e) => return Err(RunErr::Wait(e.to_string())),
        }
    }
}

/// **venv の素にする Python。** 機械に入っている物を使います。
///
/// `find_python` と違って**利用者の venv は見ない** — 自分自身を素にして
/// 作り直すと、入れ子になって元の Python が分からなくなる。
///
/// *同梱の Python は見ません*(2026-08-24 に同梱をやめました)。
fn base_python() -> PathBuf {
    if let Some(p) = std::env::var_os("JO_PYTHON") {
        return p.into();
    }
    "python3".into()
}


/// Looks for the machine's certificate bundle (None when it is not found).
///
/// **A Python that is shipped bakes in its own path.** The bundled python
/// looked for "/install/ssl/cert.pem" on the machine it was built on, which is
/// not there on the machine it was shipped to, so **every https request
/// failed** (hit on 2026-08-14 with the sample weather forecast. The venv on
/// this machine was broken too, still pointing at a path under the old name).
/// So the side that runs Python tells it the machine's bundle through
/// `SSL_CERT_FILE`. The location differs between distributions, so we look in
/// the order they are commonly found
pub fn ca_bundle() -> Option<PathBuf> {
    const CANDS: &[&str] = &[
        "/etc/ssl/certs/ca-certificates.crt",       // Debian/Ubuntu
        "/etc/pki/tls/certs/ca-bundle.crt",         // Fedora/RHEL
        "/etc/ssl/ca-bundle.pem",                   // openSUSE
        "/etc/ssl/cert.pem",                        // Alpine/macOS(Homebrew)
        "/usr/local/etc/openssl/cert.pem",          // macOS(Homebrew の別置き)
    ];
    CANDS.iter().map(PathBuf::from).find(|p| p.exists())
}

/// 子の Python に渡す環境。いまは証明書の道だけ。
/// **既に指されていれば触らない**(利用者の設定が勝つ)
pub fn py_env() -> Vec<(&'static str, String)> {
    if std::env::var_os("SSL_CERT_FILE").is_some() {
        return Vec::new();
    }
    ca_bundle()
        .map(|p| vec![("SSL_CERT_FILE", p.display().to_string())])
        .unwrap_or_default()
}

/// **いま開いている綴り(フォルダ)。** アプリがフォルダを開いたときに置きます。
///
/// エディタと同じで、*作業しているフォルダの `.venv` を最優先*にするためです
/// (2026-08-24 発注者「zed と同じように作業ディレクトリー内の仮想環境を
/// 優先でいいでしょう」)。ここが空なら、今までどおりの順で探します。
static FOLDER: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);

/// いま開いている綴りを教える。アプリがフォルダを開いた回に呼びます。
pub fn set_work_dir(dir: Option<PathBuf>) {
    if let Ok(mut g) = FOLDER.lock() {
        *g = dir;
    }
}

/// いま開いている綴り(試験と、案内の文言のため)。
pub fn work_dir() -> Option<PathBuf> {
    FOLDER.lock().ok().and_then(|g| g.clone())
}

/// **人が選んだ Python**(2026-09-04 発注者「自由に環境が選択できるのがいい」)。
///
/// 設定の「Python の場所」です。アプリが起動のときに渡します。
/// **`JO_PYTHON` の次に強い** — 環境変数はその場の差し替えなので、
/// 設定より強いままにします
static CHOSEN: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);

/// 使う Python を教える。空を渡すと「決めていない」に戻ります。
pub fn set_python(p: Option<PathBuf>) {
    if let Ok(mut g) = CHOSEN.lock() {
        *g = p.filter(|x| !x.as_os_str().is_empty());
    }
}

/// 人が選んだ Python(設定の画面に出すため)。
pub fn chosen_python() -> Option<PathBuf> {
    CHOSEN.lock().ok().and_then(|g| g.clone())
}

/// **この機械にある Python を探す**(2026-09-04 発注者「デフォルトは、
/// プロジェクトディレクトリーの .venv にして」「あとよくつかわれるものを
/// さがすようにしたらいい」)。
///
/// 設定の「Python の場所」に並べる候補です。**先頭が既定** — 開いている
/// フォルダの `.venv` です(エディタと同じ作法)。その後は、よく使われる
/// 置き場を順に見ます。
///
/// 実在する物だけを返し、同じ道は1つにまとめます。**中身は確かめません** —
/// polars や matplotlib が入っているかは走らせて分かることで、
/// ここで確かめると窓が開くたびに遅くなります。
pub fn python_candidates() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    let mut push = |p: PathBuf| {
        if p.exists() && !out.contains(&p) {
            out.push(p);
        }
    };
    // 1. **開いているフォルダの仮想環境**(既定)。`.venv` が先で、`venv` も見ます
    if let Some(d) = work_dir() {
        for na in [".venv", "venv", ".env"] {
            push(d.join(na).join("bin/python"));
            push(d.join(na).join("Scripts/python.exe"));
        }
    }
    // 2. 走っている実行ファイルから遡った `.venv`(綴りの中から起こしたとき)
    if let Ok(exe) = std::env::current_exe() {
        for dir in exe.ancestors().skip(1).take(6) {
            push(dir.join(".venv/bin/python"));
            push(dir.join(".venv/Scripts/python.exe"));
        }
    }
    // 3. **よく使われる置き場。** 家の下の仮想環境と、環境の管理の道具
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        for na in [".venv", "venv"] {
            push(home.join(na).join("bin/python"));
        }
        // uv / conda / mamba / pyenv。いずれも「環境ごとに1つ」の形
        for (base, mid) in [
            (".local/share/uv/python", ""),
            ("miniconda3/envs", "bin/python"),
            ("anaconda3/envs", "bin/python"),
            ("micromamba/envs", "bin/python"),
            (".pyenv/versions", "bin/python"),
            (".virtualenvs", "bin/python"),
        ] {
            let d = home.join(base);
            let Ok(rd) = std::fs::read_dir(&d) else { continue };
            let mut got: Vec<PathBuf> = rd
                .flatten()
                .map(|e| e.path())
                .map(|p| if mid.is_empty() { p.join("bin/python3") } else { p.join(mid) })
                .filter(|p| p.exists())
                .collect();
            got.sort();
            for p in got {
                push(p);
            }
        }
        // conda / miniconda の base
        for base in ["miniconda3/bin/python", "anaconda3/bin/python"] {
            push(home.join(base));
        }
    }
    // 4. 機械の Python。**最後** — 仮想環境の方が期待に合います
    for p in ["/usr/local/bin/python3", "/usr/bin/python3", "/opt/homebrew/bin/python3"] {
        push(PathBuf::from(p));
    }
    out
}

/// 裏方の Python を探す。
/// **JO_PYTHON → 人が選んだ物 → 綴りの .venv → 開発機の .venv →
/// 利用者の venv → python3**。
/// matplotlib が居るかは実行して分かる(居なければ status で言う)。
///
/// # 同梱の Python は見ません(2026-08-24 発注者)
///
/// 前は最後から2番目に「配る形に同梱した Python」を見ていました。
/// *同梱をやめたので、この段も外しました。* 同梱の Python は読むだけの物で、
/// matplotlib も polars も入っていません — 結局その2つは利用者が
/// `.venv` に入れる必要があり、*同梱があってもなくても手順は同じ*でした。
pub fn find_python() -> std::path::PathBuf {
    if let Some(p) = std::env::var_os("JO_PYTHON") {
        return p.into();
    }
    // **人が選んだ物**(設定の「Python の場所」)。2026-09-04
    if let Some(p) = chosen_python() {
        return p;
    }
    // **開いている綴りの `.venv` がいちばん強い。** エディタと同じ作法です。
    // 同じフォルダを JupyterLab とエディタと officework が見ているとき、
    // *3つとも同じ Python を使う*のが期待される動きです
    if let Some(d) = work_dir() {
        let p = d.join(".venv/bin/python");
        if p.exists() {
            return p;
        }
        let w = d.join(".venv/Scripts/python.exe"); // Windows の venv
        if w.exists() {
            return w;
        }
    }
    // **開発機を先に見る。** 実行ファイルを遡って `.venv` が見つかるのは
    // 「リポジトリの中から走らせている」印で、そのときは repo の `.venv`
    // (polars 等が入っている物)が正しい。配った物の実行ファイルは
    // リポジトリの中に居ないので、ここは素通りする。
    //
    // **この順を間違えて一度踏んだ**(2026-08-17): 利用者の venv を先に
    // 見る形にしたら、開発機で出来たての空の venv が repo の `.venv` に
    // 勝ち、polars が見えなくなった
    let venv = std::path::Path::new(".venv/bin/python");
    if venv.exists() {
        return venv.into();
    }
    // 実行ファイルの場所から遡って探す(target/release/calc → リポジトリ直下)。
    // **どこから起動しても同じ python に当たる** — CWD 頼みだと
    // 「polars がありません」になり、ピボットが置けない
    // (発注者の実機で踏んだ 2026-08-07)
    if let Ok(exe) = std::env::current_exe() {
        for dir in exe.ancestors().skip(1) {
            let p = dir.join(".venv/bin/python");
            if p.exists() {
                return p;
            }
        }
    }
    // **利用者が足した物がここに載る**(~/.config/officework/.venv)。
    // 同梱より先に見るのがこの順の要 — 同梱は読むだけの物で、足した物は
    // こちらに居る。`--system-site-packages` なので同梱の中身も見える。
    // **壊れていたら飛ばす**(次の同梱に落ちる)— 直すのは ensure_venv の仕事
    if let Some(p) = venv_python() {
        if !venv_broken() {
            return p;
        }
    }
    "python3".into()
}

// ---- 裏方の台本(呼ぶ側がデータを JSON 等で渡す)----------------------------
//
// **これらは「指図 → 答え」の純関数**(2026-08-16 に契約を書き留めた)。
// 呼ぶ側(Rust)が選択範囲を読んで JSON に組み、台本はそれだけを見て
// 答え(画像・CSV・数)を返す。**ブックには触れない** — RPC の口も
// `officework` の取り込みも持たない。
//
// 利用者がリボンに足すマクロ(`officework.ribbon` の entry)は**別の契約**で、押されたら
// RPC で動いているブックを操る。揃えようとすると、こちらの台本に
// 今は無いブックへの手を与えることになる — 見た目のために安全を下げる
// 取引なので、揃えない。**2つの契約があることを書いておく方を選んだ。**

/// グラフの台本(matplotlib)。データは JSON で渡す。
/// 日本語は機械のフォントを matplotlib に登録して出す(豆腐にしない)。
pub const CHART_PY: &str = r#"
import json, sys
import matplotlib
matplotlib.use("Agg")
import numpy as np
from matplotlib import font_manager, pyplot as plt

spec = json.load(open(sys.argv[1], encoding="utf-8"))
if spec.get("font"):
    try:
        font_manager.fontManager.addfont(spec["font"])
        plt.rcParams["font.family"] = font_manager.FontProperties(
            fname=spec["font"]).get_name()
    except Exception:
        pass
labels = spec["labels"]
x = np.arange(len(labels))
series = spec["series"] or [{"name": "", "values": [0] * len(labels)}]
n = len(series)
w = 0.8 / n
fig, ax = plt.subplots(figsize=(6.4, 4.0))
# 種類は指図から。無ければ棒(これまでどおり)。
# 種類は6つ: bar(縦棒) / barh(横棒) / line(折れ線) / area(面) /
# pie(円) / scatter(散布図)。推奨グラフの一覧と同じ並びです
kind = spec.get("kind", "bar")

def nums(vs):
    return [float("nan") if v is None else v for v in vs]

def as_float(t):
    try:
        return float(str(t).replace(",", ""))
    except ValueError:
        return float("nan")

if kind == "pie":
    # 円は1系列だけ描く(2列目以降は使わない)。負や空は 0 にする
    vals = [0 if (v is None or v < 0) else v for v in series[0]["values"]]
    if sum(vals) > 0:
        ax.pie(vals, labels=labels, autopct="%1.0f%%", startangle=90,
               counterclock=False)
    ax.set_aspect("equal")
    if series[0]["name"]:
        ax.set_title(series[0]["name"])
elif kind == "scatter":
    # 散布図は1列目を X の数として読む(項目名ではない)
    xs = [as_float(t) for t in labels]
    for s in series:
        ax.scatter(xs, nums(s["values"]), label=s["name"], s=18)
else:
    for i, s in enumerate(series):
        if kind == "line":
            # **空の所は線を切る。**予測シートは実績と予測を別の列に置くので、
            # 0 として繋ぐと谷ができる
            ax.plot(x, nums(s["values"]), marker="", label=s["name"])
        elif kind == "area":
            ys = [0 if v is None else v for v in s["values"]]
            ax.fill_between(x, ys, alpha=0.4, label=s["name"])
            ax.plot(x, ys, linewidth=1)
        elif kind == "barh":
            vals = [0 if v is None else v for v in s["values"]]
            ax.barh(x + (i - (n - 1) / 2) * w, vals, w, label=s["name"])
        else:
            vals = [0 if v is None else v for v in s["values"]]
            ax.bar(x + (i - (n - 1) / 2) * w, vals, w, label=s["name"])
    if kind == "barh":
        ax.set_yticks(x)
        ax.set_yticklabels(labels)
        ax.invert_yaxis()
    else:
        ax.set_xticks(x)
        ax.set_xticklabels(labels)
        # 目盛りが多いときは間引いて傾ける。全部まっすぐ出すと重なって読めない
        if len(labels) > 10:
            step = (len(labels) + 9) // 10
            for k, t in enumerate(ax.get_xticklabels()):
                t.set_visible(k % step == 0)
            for t in ax.get_xticklabels():
                t.set_rotation(45)
                t.set_ha("right")
if n > 1 and kind != "pie":
    ax.legend()
fig.tight_layout()
fig.savefig(spec["out"], dpi=100)
"#;

pub const CSV_PY: &str = r#"
import csv, sys

# argv: path [文字コード|auto] [区切り|auto]
path = sys.argv[1]
want_enc = sys.argv[2] if len(sys.argv) > 2 else "auto"
want_delim = sys.argv[3] if len(sys.argv) > 3 else "auto"
raw = open(path, "rb").read()
text = None
used_enc = ""
encs = ("utf-8-sig", "cp932", "latin-1") if want_enc == "auto" else (want_enc,)
for enc in encs:
    try:
        text = raw.decode(enc)
        used_enc = enc
        break
    except UnicodeDecodeError:
        continue
if text is None:
    sys.exit("その文字コードでは読めません" if want_enc != "auto" else "文字コードが判定できません")
if want_delim == "auto":
    try:
        dialect = csv.Sniffer().sniff(text[:4096], delimiters=",\t;")
    except csv.Error:
        dialect = csv.excel_tab if "\t" in text[:4096] else csv.excel
    used_delim = dialect.delimiter
    rows = list(csv.reader(text.splitlines(), dialect))
else:
    used_delim = want_delim
    rows = list(csv.reader(text.splitlines(), delimiter=want_delim))
# 1行目は下ごしらえの報告(使った文字コード・区切り)
meta = "\x01" + "\x1f".join((used_enc, used_delim))
out = meta + "\x1e" + "\x1e".join("\x1f".join(row) for row in rows)
sys.stdout.buffer.write(out.encode("utf-8"))
"#;

// 方程式の台本(EQ_PY)は無くなった。数式はエンジン(kumihan::suushiki、
// typst + mitex)が組む(2026-09-02)

/// テキストアートの台本(matplotlib)。太字+塗り+縁取りの飾り文字を
/// 透過 PNG に描く(色は calc の緑)。
pub const TEXTART_PY: &str = r##"
import json, sys
import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
import matplotlib.patheffects as pe
from matplotlib import font_manager

spec = json.load(open(sys.argv[1], encoding="utf-8"))
if spec.get("font"):
    try:
        font_manager.fontManager.addfont(spec["font"])
        plt.rcParams["font.family"] = font_manager.FontProperties(
            fname=spec["font"]).get_name()
    except Exception:
        pass
fig = plt.figure()
t = fig.text(0.05, 0.5, spec["tex"], fontsize=44, fontweight="bold",
             color="#1B6E3C",
             path_effects=[pe.withStroke(linewidth=6, foreground="#D5E8DC")])
fig.canvas.draw()
bbox = t.get_window_extent()
fig.set_size_inches(bbox.width / fig.dpi + 0.2, bbox.height / fig.dpi + 0.2)
plt.savefig(spec["out"], dpi=200, transparent=True)
"##;

/// 図形のスクリプト(matplotlib)。指図は `{"kind": prstGeom の名前, "out": 出力}`。
/// 形は 0〜1 の箱の中の点の並びで持ち、透過 PNG に描きます(色は calc の緑)。
/// 描ける名前は表の画面の図形の一覧(`shape_kind`)と同じです。知らない名前は四角です。
pub const SHAPE_PY: &str = r##"
import json, math, sys
import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
from matplotlib import patches

spec = json.load(open(sys.argv[1], encoding="utf-8"))
kind = spec.get("kind", "rect")
FILL = "#D5E8DC"
LINE = "#1B6E3C"
LW = 2.0

# 座標は 0..1 の箱です。y は上が 1 です
def star(n, inner):
    pts = []
    for i in range(2 * n):
        r = 0.5 if i % 2 == 0 else inner
        a = math.pi / 2 + i * math.pi / n
        pts.append((0.5 + r * math.cos(a), 0.5 + r * math.sin(a)))
    return pts

def regular(n):
    return [(0.5 + 0.5 * math.cos(math.pi / 2 + 2 * math.pi * i / n),
             0.5 + 0.5 * math.sin(math.pi / 2 + 2 * math.pi * i / n)) for i in range(n)]

def arrow_right():
    return [(0, 0.3), (0.6, 0.3), (0.6, 0.05), (1, 0.5), (0.6, 0.95), (0.6, 0.7), (0, 0.7)]

def flip_x(pts):
    return [(1 - x, y) for x, y in pts]

def swap(pts):
    return [(y, x) for x, y in pts]

def rot90(pts):
    return [(y, 1 - x) for x, y in pts]

POLY = {
    "rect": [(0, 0), (1, 0), (1, 1), (0, 1)],
    "triangle": [(0.5, 1), (1, 0), (0, 0)],
    "rtTriangle": [(0, 1), (1, 0), (0, 0)],
    "parallelogram": [(0.25, 1), (1, 1), (0.75, 0), (0, 0)],
    "trapezoid": [(0.25, 1), (0.75, 1), (1, 0), (0, 0)],
    "diamond": [(0.5, 1), (1, 0.5), (0.5, 0), (0, 0.5)],
    "pentagon": regular(5),
    "hexagon": [(0.25, 1), (0.75, 1), (1, 0.5), (0.75, 0), (0.25, 0), (0, 0.5)],
    "octagon": [(0.3, 1), (0.7, 1), (1, 0.7), (1, 0.3), (0.7, 0), (0.3, 0), (0, 0.3), (0, 0.7)],
    "plus": [(0.35, 1), (0.65, 1), (0.65, 0.65), (1, 0.65), (1, 0.35), (0.65, 0.35),
             (0.65, 0), (0.35, 0), (0.35, 0.35), (0, 0.35), (0, 0.65), (0.35, 0.65)],
    "rightArrow": arrow_right(),
    "leftArrow": flip_x(arrow_right()),
    "upArrow": swap(arrow_right()),
    "downArrow": [(x, 1 - y) for x, y in swap(arrow_right())],
    "leftRightArrow": [(0, 0.5), (0.25, 0.05), (0.25, 0.3), (0.75, 0.3), (0.75, 0.05), (1, 0.5),
                       (0.75, 0.95), (0.75, 0.7), (0.25, 0.7), (0.25, 0.95)],
    "upDownArrow": swap([(0, 0.5), (0.25, 0.05), (0.25, 0.3), (0.75, 0.3), (0.75, 0.05), (1, 0.5),
                         (0.75, 0.95), (0.75, 0.7), (0.25, 0.7), (0.25, 0.95)]),
    "mathPlus": [(0.4, 0.9), (0.6, 0.9), (0.6, 0.6), (0.9, 0.6), (0.9, 0.4), (0.6, 0.4),
                 (0.6, 0.1), (0.4, 0.1), (0.4, 0.4), (0.1, 0.4), (0.1, 0.6), (0.4, 0.6)],
    "mathMinus": [(0.1, 0.6), (0.9, 0.6), (0.9, 0.4), (0.1, 0.4)],
    "flowChartProcess": [(0, 0), (1, 0), (1, 1), (0, 1)],
    "flowChartDecision": [(0.5, 1), (1, 0.5), (0.5, 0), (0, 0.5)],
    "flowChartInputOutput": [(0.2, 1), (1, 1), (0.8, 0), (0, 0)],
    "star4": star(4, 0.2),
    "star5": star(5, 0.22),
    "star6": star(6, 0.3),
    "star8": star(8, 0.35),
    "wedgeRectCallout": [(0, 1), (1, 1), (1, 0.3), (0.45, 0.3), (0.25, 0), (0.3, 0.3), (0, 0.3)],
    "path": [(0.05, 0.1), (0.5, 0.9), (0.95, 0.1)],
}

fig = plt.figure(figsize=(2.4, 1.6))
ax = fig.add_axes([0.04, 0.04, 0.92, 0.92])
ax.set_xlim(0, 1)
ax.set_ylim(0, 1)
ax.set_aspect("auto")
ax.axis("off")
kw = dict(facecolor=FILL, edgecolor=LINE, linewidth=LW, joinstyle="round")

def add_poly(pts, **k):
    ax.add_patch(patches.Polygon(pts, closed=True, **k))

if kind in POLY:
    add_poly(POLY[kind], **kw)
elif kind == "roundRect":
    ax.add_patch(patches.FancyBboxPatch((0.03, 0.03), 0.94, 0.94,
                 boxstyle="round,pad=0,rounding_size=0.15", mutation_aspect=1.5, **kw))
elif kind in ("ellipse", "flowChartConnector"):
    ax.add_patch(patches.Ellipse((0.5, 0.5), 0.98, 0.98, **kw))
elif kind == "flowChartTerminator":
    # 両端が半円の箱。半円は点を並べて作ります
    pts = []
    for i in range(25):
        a = -math.pi / 2 + math.pi * i / 24
        pts.append((0.8 + 0.2 * math.cos(a), 0.5 + 0.3 * math.sin(a)))
    for i in range(25):
        a = math.pi / 2 + math.pi * i / 24
        pts.append((0.2 + 0.2 * math.cos(a), 0.5 + 0.3 * math.sin(a)))
    add_poly(pts, **kw)
elif kind == "flowChartDocument":
    pts = [(0, 1), (1, 1), (1, 0.2)]
    for i in range(21):
        t = i / 20
        pts.append((1 - t, 0.2 + 0.12 * math.sin(2 * math.pi * t)))
    add_poly(pts, **kw)
elif kind == "wedgeEllipseCallout":
    pts = []
    for i in range(48):
        a = 2 * math.pi * i / 48
        pts.append((0.5 + 0.48 * math.cos(a), 0.62 + 0.36 * math.sin(a)))
    # 尻尾は左下へ出します
    pts = pts[:30] + [(0.2, 0.0)] + pts[33:]
    add_poly(pts, **kw)
elif kind == "mathMultiply":
    pts = [(0.15, 0.25), (0.25, 0.15), (0.5, 0.4), (0.75, 0.15), (0.85, 0.25), (0.6, 0.5),
           (0.85, 0.75), (0.75, 0.85), (0.5, 0.6), (0.25, 0.85), (0.15, 0.75), (0.4, 0.5)]
    add_poly(pts, **kw)
elif kind == "mathEqual":
    add_poly([(0.1, 0.72), (0.9, 0.72), (0.9, 0.56), (0.1, 0.56)], **kw)
    add_poly([(0.1, 0.44), (0.9, 0.44), (0.9, 0.28), (0.1, 0.28)], **kw)
elif kind == "mathNotEqual":
    add_poly([(0.1, 0.72), (0.9, 0.72), (0.9, 0.56), (0.1, 0.56)], **kw)
    add_poly([(0.1, 0.44), (0.9, 0.44), (0.9, 0.28), (0.1, 0.28)], **kw)
    ax.plot([0.3, 0.7], [0.08, 0.92], color=LINE, linewidth=LW * 1.5)
elif kind == "line":
    ax.plot([0.02, 0.98], [0.5, 0.5], color=LINE, linewidth=LW)
else:
    add_poly(POLY["rect"], **kw)

fig.savefig(spec["out"], dpi=200, transparent=True)
"##;

/// SmartArt のスクリプト(matplotlib)。指図は `{"layout": 図解の種類,
/// "items": [項目の字…], "font": 書体のファイル, "out": 出力}`。
/// 図解の種類は表の画面の SmartArt の一覧と同じ 13 種です。項目の数は
/// いくつでもよく、箱の大きさは数に合わせて決めます。
pub const SMARTART_PY: &str = r##"
import json, math, sys
import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
from matplotlib import font_manager, patches

spec = json.load(open(sys.argv[1], encoding="utf-8"))
if spec.get("font"):
    try:
        font_manager.fontManager.addfont(spec["font"])
        plt.rcParams["font.family"] = font_manager.FontProperties(
            fname=spec["font"]).get_name()
    except Exception:
        pass
layout = spec.get("layout", "block-list")
items = [str(t) for t in spec.get("items", [])] or ["1", "2", "3"]
n = len(items)
FILL = "#D5E8DC"
LINE = "#1B6E3C"
LW = 1.6

def wrap(t, width):
    """長い字は折ります。日本語は字数で、英語は語の切れ目で折ります"""
    out, line = [], ""
    for word in t.replace("\n", " ").split(" "):
        cand = (line + " " + word).strip()
        if len(cand) > width and line:
            out.append(line)
            line = word
        else:
            line = cand
    if line:
        out.append(line)
    res = []
    for l in out:
        while len(l) > width:
            res.append(l[:width])
            l = l[width:]
        res.append(l)
    return "\n".join(res)

# 図は 100 × 56 の箱に組みます(横長。本文の幅に合わせて縮みます)
W, H = 100.0, 56.0
fig = plt.figure(figsize=(6.4, 3.6))
ax = fig.add_axes([0, 0, 1, 1])
ax.set_xlim(0, W)
ax.set_ylim(0, H)
ax.axis("off")
kw = dict(facecolor=FILL, edgecolor=LINE, linewidth=LW)
fs = 11 if n <= 4 else 9

def box(x, y, w, h, text=None, round_=False, fill=True):
    k = dict(kw)
    if not fill:
        k["facecolor"] = "none"
    if round_:
        ax.add_patch(patches.FancyBboxPatch((x, y), w, h,
                     boxstyle="round,pad=0,rounding_size=%.2f" % (min(w, h) * 0.2), **k))
    else:
        ax.add_patch(patches.Rectangle((x, y), w, h, **k))
    if text is not None:
        ax.text(x + w / 2, y + h / 2, wrap(text, max(4, int(w / 3.2))),
                ha="center", va="center", fontsize=fs, color="#1B1B1B")

def ellipse(cx, cy, w, h, text=None, fill=True):
    k = dict(kw)
    if not fill:
        k["facecolor"] = "none"
    ax.add_patch(patches.Ellipse((cx, cy), w, h, **k))
    if text is not None:
        ax.text(cx, cy, wrap(text, max(4, int(w / 3.2))), ha="center", va="center",
                fontsize=fs, color="#1B1B1B")

def arrow(x0, y0, x1, y1, curve=0.0):
    ax.annotate("", xy=(x1, y1), xytext=(x0, y0),
                arrowprops=dict(arrowstyle="-|>", color=LINE, lw=LW,
                                connectionstyle="arc3,rad=%.2f" % curve))

def row_boxes(round_):
    gap = 3.0
    w = (W - 4 - gap * (n - 1)) / n
    h = min(24.0, w * 0.8)
    y = (H - h) / 2
    for i, t in enumerate(items):
        box(2 + i * (w + gap), y, w, h, t, round_)

if layout == "block-list":
    row_boxes(True)
elif layout == "vbox-list":
    gap = 2.0
    h = (H - 4 - gap * (n - 1)) / n
    for i, t in enumerate(items):
        box(10, H - 2 - (i + 1) * h - i * gap, W - 20, h, t)
elif layout == "pyramid-list":
    gap = 2.0
    h = (H - 4 - gap * (n - 1)) / n
    for i, t in enumerate(items):
        w = 40 + (W - 50) * i / max(1, n - 1)
        box((W - w) / 2, H - 2 - (i + 1) * h - i * gap, w, h, t, True)
elif layout == "basic-process":
    gap = 8.0
    w = (W - 4 - gap * (n - 1)) / n
    h = min(24.0, w * 0.8)
    y = (H - h) / 2
    for i, t in enumerate(items):
        x = 2 + i * (w + gap)
        box(x, y, w, h, t)
        if i < n - 1:
            arrow(x + w + 0.5, H / 2, x + w + gap - 0.5, H / 2)
elif layout == "chevron-process":
    gap = 1.5
    w = (W - 4 - gap * (n - 1)) / n
    h = 24.0
    y = (H - h) / 2
    tip = min(6.0, w * 0.3)
    for i, t in enumerate(items):
        x = 2 + i * (w + gap)
        pts = [(x, y), (x + w - tip, y), (x + w, y + h / 2), (x + w - tip, y + h),
               (x, y + h)]
        if i > 0:
            pts.append((x + tip, y + h / 2))
        ax.add_patch(patches.Polygon(pts, closed=True, **kw))
        ax.text(x + w / 2 + (tip / 2 if i > 0 else 0) - tip / 2, y + h / 2,
                wrap(t, max(4, int(w / 3.2))), ha="center", va="center", fontsize=fs)
elif layout == "timeline":
    ax.plot([4, W - 4], [H / 2, H / 2], color=LINE, linewidth=LW * 1.5)
    step = (W - 16) / max(1, n - 1) if n > 1 else 0
    for i, t in enumerate(items):
        x = 8 + i * step if n > 1 else W / 2
        ellipse(x, H / 2, 3.2, 3.2 * W / H * 0.56)
        above = i % 2 == 0
        y = H / 2 + (6 if above else -6)
        ax.text(x, y, wrap(t, 12), ha="center", va="bottom" if above else "top", fontsize=fs)
elif layout in ("basic-cycle", "block-cycle"):
    cx, cy = W / 2, H / 2
    rx, ry = W * 0.36, H * 0.36
    cs = []
    for i in range(n):
        a = math.pi / 2 - 2 * math.pi * i / n
        cs.append((cx + rx * math.cos(a), cy + ry * math.sin(a)))
    for i, t in enumerate(items):
        x, y = cs[i]
        if layout == "basic-cycle":
            ellipse(x, y, 22, 12, t)
        else:
            box(x - 11, y - 6, 22, 12, t)
    for i in range(n):
        (x0, y0), (x1, y1) = cs[i], cs[(i + 1) % n]
        # 箱の縁から縁へ。真ん中同士を結ぶと箱の中を通ります
        dx, dy = x1 - x0, y1 - y0
        d = math.hypot(dx / 11, dy / 6) or 1
        sx, sy = x0 + dx / d, y0 + dy / d
        ex, ey = x1 - dx / d, y1 - dy / d
        arrow(sx, sy, ex, ey, curve=-0.25)
elif layout in ("org-chart", "hierarchy"):
    root, kids = items[0], items[1:]
    box(W / 2 - 14, H - 16, 28, 12, root, layout == "hierarchy")
    if kids:
        m = len(kids)
        gap = 2.0
        w = min(28.0, (W - 4 - gap * (m - 1)) / m)
        total = m * w + (m - 1) * gap
        x0 = (W - total) / 2
        ax.plot([W / 2, W / 2], [H - 16, H - 22], color=LINE, linewidth=LW)
        if m > 1:
            ax.plot([x0 + w / 2, x0 + total - w / 2], [H - 22, H - 22], color=LINE, linewidth=LW)
        for i, t in enumerate(kids):
            x = x0 + i * (w + gap)
            ax.plot([x + w / 2, x + w / 2], [H - 22, H - 28], color=LINE, linewidth=LW)
            box(x, H - 40, w, 12, t, layout == "hierarchy")
elif layout == "venn":
    cx, cy = W / 2, H / 2
    r = 0.22 if n > 2 else 0.3
    rx, ry = W * r, H * r * 1.35
    for i, t in enumerate(items):
        if n == 1:
            x, y = cx, cy
        elif n == 2:
            x, y = cx + (i - 0.5) * rx * 0.9, cy
        else:
            a = math.pi / 2 - 2 * math.pi * i / n
            x, y = cx + rx * 0.5 * math.cos(a), cy + ry * 0.45 * math.sin(a)
        ax.add_patch(patches.Ellipse((x, y), rx * 2, ry * 2, facecolor=FILL, alpha=0.55,
                                     edgecolor=LINE, linewidth=LW))
        if n == 1:
            tx, ty = x, y
        elif n == 2:
            tx, ty = x + (i - 0.5) * rx * 0.9, y
        else:
            tx, ty = cx + rx * 1.05 * math.cos(a), cy + ry * 0.95 * math.sin(a)
        ax.text(tx, ty, wrap(t, 10), ha="center", va="center", fontsize=fs)
elif layout == "matrix":
    gap = 2.0
    w, h = (W - 20 - gap) / 2, (H - 4 - gap) / 2
    for i in range(4):
        r, c = divmod(i, 2)
        t = items[i] if i < n else ""
        box(10 + c * (w + gap), H - 2 - (r + 1) * h - r * gap, w, h, t)
elif layout == "pyramid":
    h = (H - 4) / n
    for i, t in enumerate(items):
        top = H - 2 - i * h
        # いちばん上も少し幅を持たせます。尖らせると字が外にはみ出します
        wt = (W - 20) * (i + 0.5) / (n + 0.5)
        wb = (W - 20) * (i + 1.5) / (n + 0.5)
        pts = [(W / 2 - wt / 2, top), (W / 2 + wt / 2, top),
               (W / 2 + wb / 2, top - h), (W / 2 - wb / 2, top - h)]
        ax.add_patch(patches.Polygon(pts, closed=True, **kw))
        ax.text(W / 2, top - h / 2, wrap(t, 14), ha="center", va="center", fontsize=fs)
else:
    row_boxes(False)

fig.savefig(spec["out"], dpi=150, transparent=True)
"##;

/// ソルバーの台本(scipy)。指図は JSON、答えは \x1f 区切りの変数の値。
pub const SOLVER_PY: &str = r#"
import json, sys
from scipy.optimize import linprog

spec = json.load(open(sys.argv[1], encoding="utf-8"))
n = len(spec["c"])
lo = 0 if spec["nonneg"] else None
# 枠は変数ごと。無ければ従来どおり(非負なら 0 から)
bounds = [tuple(b) for b in spec.get("bounds") or []] or [(lo, None)] * n
# 整数の印(0=普通 1=整数)。全部 0 なら渡さない — 素の LP のままにする
integrality = spec.get("integrality") or []
kw = {}
if any(integrality):
    # **HiGHS の分枝限定**(scipy 1.9 以降)。バイナリは 0〜1 の枠つきの整数
    kw["integrality"] = integrality
r = linprog(
    c=spec["c"],
    A_ub=spec["aub"] or None,
    b_ub=spec["bub"] or None,
    A_eq=spec["aeq"] or None,
    b_eq=spec["beq"] or None,
    bounds=bounds,
    method="highs",
    **kw,
)
if not r.success:
    sys.exit("解がありません: " + str(r.message))
# **整数の答えは丸めて返す。** 分枝限定は 3.0000000001 のような値を返す
# ことがあり、そのままセルに置くと「整数にしたのに整数でない」に見えます
out = [round(v) if i < len(integrality) and integrality[i] else v
       for i, v in enumerate(r.x)]
sys.stdout.write("\x1f".join("%.12g" % v for v in out))
"#;

/// ピボットの台本(polars)。指図は JSON、答えは CSV 取り込みと同じ
/// 区切りの印(\x1e 行 / \x1f 欄)で返す。
/// **予測シートの中身**(2026-08-22。台帳の [大])。
///
/// 加法の Holt-Winters(指数平滑)です。水準・傾き・季節の3つを、
/// 1期先の誤差で少しずつ直しながら進みます。α・β・γ は当てはまりが
/// いちばん良くなる所を scipy が探します。
///
/// **季節の長さは自動で選びます。**ただし2つの条件を付けました。
///
/// * 3周期ぶん無い長さは試さない(2周期では、たまたま似た形が2度出ただけの
///   ものを季節と呼んでしまいます)
/// * 季節の振れが雑音の2倍に届かないなら季節としない(ただの上り坂+雑音に
///   季節 3 を見つけたので足しました)
///
/// 区間は ETS(A,A,A) の分散の式から出します。**見込みであって約束では
/// ありません** — 呼ぶ側はそう言って出します。
pub const FORECAST_PY: &str = r#"
import json, sys
import numpy as np
from scipy.optimize import minimize
from scipy.stats import norm

spec = json.load(open(sys.argv[1], encoding="utf-8"))
y = np.asarray(spec["values"], dtype=float)
h = int(spec.get("horizon", 6))
conf = float(spec.get("conf", 0.95))
want_m = int(spec.get("season", 0))
n = len(y)

def 組む(y, m, a, b, g):
    """加法の Holt-Winters。返しは (1期先の予測の列, 最後の水準, 傾き, 季節)"""
    if m > 1:
        mu = float(y[:m].mean())
        tr = (float(y[m:2 * m].mean()) - mu) / m if n >= 2 * m else 0.0
        # **季節の初期値から傾きを抜く。**抜かないと、1周期の中の上り坂まで
        # 季節だと思い込み、当てはまりが悪くなる(見本の SSE が 2744 → 0.0)
        sea = [float(y[i] - (mu + (i - (m - 1) / 2) * tr)) for i in range(m)]
        lvl = mu - ((m - 1) / 2 + 1) * tr
    else:
        lvl, tr, sea = y[0], (y[1] - y[0]) if n > 1 else 0.0, [0.0]
    fit = []
    for t in range(n):
        s = sea[t % m] if m > 1 else 0.0
        f = lvl + tr + s
        fit.append(f)
        e = y[t] - f
        lvl2 = lvl + tr + a * e
        tr = tr + a * b * e
        if m > 1:
            sea[t % m] = s + g * e
        lvl = lvl2
    return np.asarray(fit), lvl, tr, sea

def sse(p, y, m):
    a, b, g = p
    fit, _, _, _ = 組む(y, m, a, b, g)
    r = y - fit
    v = float(np.sum(r * r))
    return v if np.isfinite(v) else 1e18

def 合わせる(y, m):
    best = None
    for start in ((0.3, 0.1, 0.1), (0.6, 0.05, 0.3), (0.05, 0.01, 0.5)):
        r = minimize(sse, start, args=(y, m), method="L-BFGS-B",
                     bounds=[(1e-4, 0.999)] * 3)
        if best is None or r.fun < best.fun:
            best = r
    a, b, g = best.x
    fit, lvl, tr, sea = 組む(y, m, a, b, g)
    k = 3 + (m if m > 1 else 1)
    s2 = float(best.fun) / max(n - k, 1)
    # AICc。季節を増やすほど当てはまるので、罰を付けて選ぶ
    ll = -0.5 * n * (np.log(2 * np.pi * max(s2, 1e-12)) + 1)
    aic = -2 * ll + 2 * k
    aicc = aic + (2 * k * (k + 1) / (n - k - 1)) if n - k - 1 > 0 else aic + 1e6
    return dict(m=m, a=a, b=b, g=g, fit=fit, lvl=lvl, tr=tr, sea=sea, s2=s2, aicc=aicc)

# 季節の長さを選ぶ。**2周期ぶん無ければその長さは試さない**
# **3周期ぶん無い長さは試さない。**2周期では、たまたま似た形が2度出ただけの
# ものを季節と呼んでしまう
候補 = [1]
if want_m > 1:
    候補 = [want_m] if n >= 2 * want_m else [1]
elif want_m == 0:
    候補 += [m for m in range(2, min(n // 3, 24) + 1)]
結果 = [合わせる(y, m) for m in 候補]
無季節 = 結果[0]
季節あり = [r for r in 結果[1:]]
best = 無季節
if 季節あり:
    c = min(季節あり, key=lambda r: r["aicc"])
    # **はっきり良いときだけ季節を採る。**AICc が 2 以上良ければ「はっきり」
    # (統計の慣例)。僅差なら季節なしに倒す — 無い季節を見つける方が害が大きい
    # **季節の振れが雑音より大きいこと**も条件にする。AICc だけだと、
    # ただの上り坂+雑音に季節 3 を見つけてしまう(実際に踏んだ)。
    # 振れ幅が残差の2倍に届かないなら、それは季節ではなく雑音
    振れ = max(c["sea"]) - min(c["sea"])
    if c["aicc"] < 無季節["aicc"] - 2.0 and 振れ >= 2 * np.sqrt(c["s2"]):
        best = c
m, a, b, g = best["m"], best["a"], best["b"], best["g"]
lvl, tr, sea = best["lvl"], best["tr"], best["sea"]

fc, lo, up = [], [], []
z = float(norm.ppf(0.5 + conf / 2))
cum = 0.0
for j in range(1, h + 1):
    s = sea[(n + j - 1) % m] if m > 1 else 0.0
    v = lvl + j * tr + s
    fc.append(float(v))
    if j > 1:
        c = a * (1 + (j - 1) * b) + (g if (m > 1 and (j - 1) % m == 0) else 0.0)
        cum += c * c
    sd = np.sqrt(best["s2"] * (1 + cum))
    lo.append(float(v - z * sd))
    up.append(float(v + z * sd))

print(json.dumps({
    "ok": True, "season": m, "alpha": a, "beta": b, "gamma": g,
    "sigma": float(np.sqrt(best["s2"])),
    "fit": [float(x) for x in best["fit"]],
    "forecast": fc, "lower": lo, "upper": up,
}, ensure_ascii=False, separators=(",", ":")))
"#;

/// **PDF の表を取り出す。**
///
/// PDF に「表」という構造はありません。あるのは字と、字の置かれた座標と、
/// 線だけです。だから表は**推し量る**ことになります。外すと、数字が黙って
/// 隣の桁へずれます。そこでこの台本は、
///
/// * まず**罫線で**切ります(`lines`)。線が引いてある表はこれで正確に取れます
/// * 線が無ければ**文字の位置で**切ります(`text`)
/// * **どちらで取ったかを必ず返します**(`lines` か `text`)。呼ぶ側は
///   それを訳して画面に出します。台本は鍵だけを返し、画面の字は作りません
///
/// 返すのは JSON で、ページごと・表ごとのセルです。**この台本は何も書き
/// 込みません** — 人が見て、押してから流し込みます。
pub const PDF_TABLE_PY: &str = r#"
import sys
import pdfplumber

path = sys.argv[1]
out = []
with pdfplumber.open(path) as pdf:
    for pno, page in enumerate(pdf.pages, start=1):
        # 罫線で切る。線の引いてある表はこれが正確
        found = []
        for how, settings in (
            ("lines", {"vertical_strategy": "lines", "horizontal_strategy": "lines"}),
            ("text", {"vertical_strategy": "text", "horizontal_strategy": "text"}),
        ):
            try:
                tables = page.extract_tables(settings)
            except Exception:
                tables = []
            # 1行1列しかないものは表ではない(ただの段落)
            tables = [t for t in tables if t and len(t) > 1 and max(len(r) for r in t) > 1]
            if tables:
                found = [(how, t) for t in tables]
                break
        for how, t in found:
            grid = [["" if c is None else str(c).replace("\n", " ").strip() for c in row]
                    for row in t]
            # 空だけの行は落とす。文字の位置で切ると、行の隙間が1行として
            # 出てくることがある(実物で見た)。**中身のある行は落としません**
            grid = [r for r in grid if any(c for c in r)]
            if len(grid) < 2:
                continue
            w = max(len(r) for r in grid)
            for r in grid:
                r.extend([""] * (w - len(r)))
            # 右端の空だけの列も落とす(同じ理由)
            while w > 1 and all(r[w - 1] == "" for r in grid):
                for r in grid:
                    r.pop()
                w -= 1
            out.append({"page": pno, "how": how, "rows": grid})

# 返しは区切り文字づけ(この形はこちらで決めたもの。JSON は要らない)
#   表と表 = \x1d / 見出しと中身 = \x1e / 行と行 = \x1e / セルとセル = \x1f
#   各表の頭は  ページ番号 \x1f 取り方(lines / text)
parts = []
for t in out:
    head = str(t["page"]) + "\x1f" + t["how"]
    body = "\x1e".join("\x1f".join(r) for r in t["rows"])
    parts.append(head + "\x1e" + body)
sys.stdout.write("\x1d".join(parts))
"#;

pub const PIVOT_PY: &str = r#"
import json, sys
import polars as pl

spec = json.load(open(sys.argv[1], encoding="utf-8"))
headers = spec["headers"]
data = {h: [row[i] for row in spec["rows"]] for i, h in enumerate(headers)}
df = pl.DataFrame(data)
# 絞り込み(見出しの ▼)。隠す値を先に落としてから集計する
for _f, _vs in spec.get("hide", []):
    if _f in df.columns and _vs:
        df = df.filter(~pl.col(_f).is_in(_vs))

# グループ化(第2版)。日付は 月/四半期/年 の札に、数は幅Nの帯に置き換える
def _grouped(col, unit):
    if unit.startswith("幅:"):
        w = float(unit[2:])
        f = pl.col(col).cast(pl.Float64, strict=False)
        lo = (f / w).floor() * w
        def _n(x):
            return str(int(x)) if float(x).is_integer() else str(x)
        # 帯の札は数字の幅で右詰め — 文字順でも 0〜49 < 50〜99 < 100〜149 に並ぶ
        _mx = df[col].cast(pl.Float64, strict=False).max()
        _wid = len(_n((_mx // w) * w + w - (1 if w.is_integer() else 0))) if _mx is not None else 0
        return (pl.when(f.is_null()).then(pl.col(col))
                .otherwise(lo.map_elements(
                    lambda v: (_n(v).rjust(_wid) + "〜" +
                               _n(v + w - (1 if w.is_integer() else 0)).rjust(_wid)),
                    return_dtype=pl.String)))
    d = pl.col(col).str.strptime(pl.Date, "%Y-%m-%d", strict=False)
    d2 = pl.col(col).str.strptime(pl.Date, "%Y/%m/%d", strict=False)
    d = pl.coalesce(d, d2)
    if unit == "years":
        out = d.dt.strftime("%Y年")
    elif unit == "quarters":
        out = (d.dt.year().cast(pl.String) + "年Q" +
               ((d.dt.month() + 2) // 3).cast(pl.String))
    else:  # months
        out = d.dt.strftime("%Y-%m")
    # 日付として読めない値はそのまま残す(黙って落とさない)
    return pl.when(d.is_null()).then(pl.col(col)).otherwise(out)

for _f, _u in spec.get("group", []):
    if _f in df.columns:
        df = df.with_columns(_grouped(_f, _u).alias(_f))
val, agg = spec["value"], spec["agg"]
# **画面に出る札は Rust が訳して渡します**(2026-08-26)。台本は鍵で
# 処理し、字は訳で書きます — ここから対訳表は引けません
AGG_LABEL = spec.get("agg_label", agg)
SUB_LABEL = spec.get("subtotal_label", "{} subtotal")
GRAND_LABEL = spec.get("grand_label", "Grand totals")
if agg != "count":
    # 数にならないものは null(集計から外れる)
    df = df.with_columns(pl.col(val).cast(pl.Float64, strict=False))
idx, cols = spec["index"], spec["columns"]
# **粒と集計の名前は英語で受けます**(2026-08-26 の移行)。Rust 側が
# 品書きの鍵をそのまま渡すので、鍵が英語になったらここも英語です
FN = {"sum": "sum", "average": "mean", "count": "len",
      "maximum": "max", "minimum": "min"}

def agg_expr():
    return {"sum": pl.sum(val), "average": pl.mean(val),
            "count": pl.len().alias(val),
            "maximum": pl.max(val), "minimum": pl.min(val)}[agg]

def table(frame, index):
    if cols:
        return frame.pivot(cols, index=index, values=val,
                           aggregate_function=FN[agg], sort_columns=True).sort(index)
    return frame.group_by(index).agg(agg_expr()).sort(index)

def stub(frame, label, index):
    # index の1列目に札を立て、残りを空にした複製。ピボットに通すことで
    # 列名の並びを main と揃えたまま「1行に集めた」答えが得られる
    ex = [pl.lit(label).alias(index[0])] + [pl.lit("").alias(i) for i in index[1:]]
    return frame.with_columns(ex)

def row_total(frame, index):
    # 行ごとの総計(列に広げたぶんを全部まとめた値)。集計の種類を守る
    return {tuple(r[:-1]): r[-1]
            for r in frame.group_by(index).agg(agg_expr().alias("_t")).rows()}

main = table(df, idx)
# 値のフィルター(第2版)。集計した後の行に掛ける — 列に広げていれば
# 行の総計、そうでなければ値の列そのもの
vf = spec.get("vfilter")
if vf:
    _op, _th = vf
    _OPS = {">": lambda x: x > _th, ">=": lambda x: x >= _th,
            "<": lambda x: x < _th, "<=": lambda x: x <= _th,
            "=": lambda x: x == _th}
    _keys = row_total(df, idx) if cols else None
    def _row_ok(r):
        x = _keys.get(tuple(r[:len(idx)])) if _keys is not None else r[-1]
        try:
            return x is not None and _OPS[_op](float(x))
        except (TypeError, ValueError, KeyError):
            return False
    main = pl.DataFrame([list(r) for r in main.rows() if _row_ok(r)],
                        schema=main.schema, orient="row") if main.height else main
    # フィルター後の物差しで小計・総計も出す — 見えない行を数えない
    df = df.filter(
        pl.concat_str([pl.col(i).cast(pl.String) for i in idx], separator="\x1f")
        .is_in([chr(31).join(str(v) for v in r[:len(idx)]) for r in main.rows()])
        if main.height else pl.lit(False))
tot_col = spec["totals"] and bool(cols)
tots = row_total(df, idx) if tot_col else {}

out = []  # (種別, 欄) 種別: d=データ s=小計 b=空行 t=総計

sub = None
if spec["subtotals"] and len(idx) >= 2:
    sub = {r[0]: list(r[1:]) for r in table(df, [idx[0]]).rows()}
    sub_tots = row_total(df, [idx[0]]) if tot_col else {}

# 1つ目の見出しで束ねながら吐く(小計・空行はその区切りごと)
groups = []
for r in main.rows():
    if groups and groups[-1][0] == r[0]:
        groups[-1][1].append(r)
    else:
        groups.append((r[0], [r]))

for g, rs in groups:
    prev = None
    for r in rs:
        cells = list(r)
        if spec["compact"] and prev is not None:
            # 繰り返しの見出しを空欄に(コンパクト形式)
            for i in range(len(idx)):
                if cells[i] == prev[i]:
                    cells[i] = ""
                else:
                    break
        if tot_col:
            cells.append(tots.get(tuple(r[:len(idx)])))
        out.append(("d", cells))
        prev = list(r)
    if sub is not None:
        cells = [SUB_LABEL.replace("{}", str(g))] + [""] * (len(idx) - 1) + sub[g]
        if tot_col:
            cells.append(sub_tots.get((g,)))
        out.append(("s", cells))
    if spec["blank_rows"] and len(idx) >= 2:
        out.append(("b", [""] * (len(main.columns) + (1 if tot_col else 0))))

if spec["totals"] and df.height:
    cells = list(table(stub(df, GRAND_LABEL, idx), idx).rows()[0])
    if tot_col:
        cells.append(df.select(agg_expr()).item())
    out.append(("t", cells))

# 並べ替え(2026-08-13、台帳「ピボットの並べ替え」)。
# **小計・空行を出しているときは掛けない** — 「d」の塊の間に区切りが
# 挟まっており、並べ替えると区切りと中身の対応が崩れるため。黙って
# 崩さずに、掛けなかったことを答えに載せる
_so = spec.get("sort", "")
if _so:
    _n = len(idx)
    _pos = [k for k, (kind, _c) in enumerate(out) if kind == "d"]
    _block = bool(_pos) and (_pos[-1] - _pos[0] + 1) == len(_pos)
    # 断るのは呼ぶ側(calc)の役目。ここは念のための素通し
    if _block and _pos:
        _rows = [out[k][1] for k in _pos]
        def _label(c):
            return tuple("" if x is None else str(x) for x in c[:_n])
        def _val(c):
            v = c[_n] if len(c) > _n else None
            return v if isinstance(v, (int, float)) else float("-inf")
        if _so == "見出しの昇順":
            _rows.sort(key=_label)
        elif _so == "見出しの降順":
            _rows.sort(key=_label, reverse=True)
        elif _so == "値の大きい順":
            _rows.sort(key=_val, reverse=True)
        elif _so == "値の小さい順":
            _rows.sort(key=_val)
        for k, c in zip(_pos, _rows):
            out[k] = ("d", c)

# 計算の種類(比率・累計・差)。データ行の値の欄だけを置き換える。
# **累計と差は小計・総計を出さない**(積み上げの途中に総計が挟まると
# 読み違えるため)ので、呼ぶ側が totals/subtotals を落として渡す
_sa = spec.get("show_as", "")
if _sa:
    _n = len(idx)  # 見出しの欄数。ここから右が値
    _cells = [c for k, c in out if k == "d"]
    if _sa == "比率":
        # 総計(全データの集計)を 100% とする
        _g = df.select(agg_expr()).item() if df.height else None
        for c in _cells:
            for j in range(_n, len(c)):
                v = c[j]
                c[j] = (v / _g) if (isinstance(v, (int, float)) and _g) else None
    elif _sa in ("累計", "差"):
        _prev = [None] * (max((len(c) for c in _cells), default=0))
        for c in _cells:
            for j in range(_n, len(c)):
                v = c[j]
                p = _prev[j]
                if isinstance(v, (int, float)):
                    if _sa == "累計":
                        c[j] = v + (p if isinstance(p, (int, float)) else 0)
                        _prev[j] = c[j]
                    else:
                        c[j] = (v - p) if isinstance(p, (int, float)) else None
                        _prev[j] = v
                else:
                    c[j] = None

def s(v):
    if v is None:
        return ""
    if _sa == "比率" and isinstance(v, float):
        return "%.1f%%" % (v * 100.0)
    if isinstance(v, float):
        return "%g" % v
    return str(v)

head = list(main.columns) + ([GRAND_LABEL] if tot_col else [])
lines = []
if cols:
    # Excel と同じ1行目の札: 「合計 / 金額」と、列に広げた見出し(月)
    label = [f"{AGG_LABEL} / {val}"] + [""] * (len(idx) - 1) + [" / ".join(cols)]
    label += [""] * (len(head) - len(label))
    lines.append("l\x1f" + "\x1f".join(label))
else:
    # 列が無いときは値の列の見出しを「合計 / 金額」に(Excel と同じ)
    head[-2 if tot_col else -1] = f"{AGG_LABEL} / {val}"
lines.append("h\x1f" + "\x1f".join(head))
for kind, cells in out:
    lines.append(kind + "\x1f" + "\x1f".join(s(v) for v in cells))
sys.stdout.buffer.write("\x1e".join(lines).encode("utf-8"))
"#;

/// **同梱の台本の一覧**(名前, 中身)。読む道を作るために名前を付けた
/// — 何が入っているかを見せない物は、直せるかどうかも判断できない。
/// 走らせる道はここからは開かない(呼ぶ側が指図を組んで初めて動く)
pub const BUNDLED: &[(&str, &str)] = &[
    ("chart", CHART_PY),
    ("pivot", PIVOT_PY),
    ("pdf_table", PDF_TABLE_PY),
    ("forecast", FORECAST_PY),
    ("solver", SOLVER_PY),
    ("csv", CSV_PY),
    ("textart", TEXTART_PY),
];

#[cfg(test)]
mod venv_tests {
    use super::*;

    /// 置き場は**マクロと同じフォルダの中**。エディタで開いたときに
    /// 隣に居ることがこの決めの理由(発注者 2026-08-17)
    #[test]
    fn venv_sits_with_the_macros() {
        assert_eq!(venv_dir().parent(), Some(config_dir().as_path()));
        assert_eq!(venv_dir().file_name().unwrap(), ".venv");
    }

    /// **If the baked-in base Python is gone, the venv is broken.**
    /// A venv keeps the path it was created with in pyvenv.cfg, so it stops
    /// working when the app is reinstalled and that path changes (hit once on
    /// 2026-08-14)
    #[test]
    fn venv_without_python_is_detected_as_broken() {
        let dir = std::env::temp_dir().join(format!("ow-venv-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let check = |cfg: &str| -> bool {
            let home = cfg
                .lines()
                .find_map(|l| l.strip_prefix("home").map(|r| r.trim_start_matches([' ', '=']).trim()));
            match home {
                Some(h) => !std::path::Path::new(h).exists(),
                None => true,
            }
        };
        // Pointing at a path that exists means it is not broken
        assert!(!check(&format!("home = {}\n", dir.display())), "在る径路を壊れていると言った");
        // Pointing at a path that is gone means it is broken
        assert!(check("home = /nowhere/bin\n"), "消えた径路を見逃した");
        // home が無い pyvenv.cfg も壊れている扱い
        assert!(check("version = 3.14.6\n"), "home の無い cfg を見逃した");

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The pip path is **returned even when it does not exist** (it is shown in
    /// the guidance)
    #[test]
    fn pip_path_is_always_printable_for_guidance() {
        let p = venv_pip();
        assert!(p.starts_with(venv_dir()));
        let name = p.file_name().unwrap().to_string_lossy().to_string();
        assert!(name.starts_with("pip"), "pip ではない: {name}");
    }
}

#[cfg(test)]
mod cage_tests {
    use super::*;

    #[test]
    fn agent_macro_never_overwrites_a_foreign_file() {
        let d = private_tmp().join("agent-macro-test");
        std::fs::create_dir_all(&d).unwrap();
        let theirs = d.join("json.py");
        std::fs::write(&theirs, "mine").unwrap();
        assert!(matches!(write_agent_macro(&theirs, b"x"), Err(AgentMacroErr::Exists)));
        assert_eq!(std::fs::read_to_string(&theirs).unwrap(), "mine");
        // A new name is written, and the same name can be written again
        let ours = d.join("fresh.py");
        write_agent_macro(&ours, b"one").unwrap();
        write_agent_macro(&ours, b"two").unwrap();
        assert_eq!(std::fs::read_to_string(&ours).unwrap(), "two");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn private_tmp_is_one_private_folder() {
        let a = private_tmp();
        assert!(a.is_dir());
        assert_eq!(a, private_tmp());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if a != std::env::temp_dir() {
                let m = std::fs::metadata(&a).unwrap().permissions().mode();
                assert_eq!(m & 0o777, 0o700);
            }
        }
    }

    fn args_of(c: &std::process::Command) -> Vec<String> {
        std::iter::once(c.get_program().to_string_lossy().to_string())
            .chain(c.get_args().map(|a| a.to_string_lossy().to_string()))
            .collect()
    }

    #[test]
    fn bwrap_sandbox_blocks_network_by_default() {
        let d = PathBuf::from("/tmp/jo-py-1");
        let py = std::path::Path::new("python3");
        let c = caged_python_with(Cage::Bwrap, py, &d, &[], false).unwrap();
        let a = args_of(&c);
        assert_eq!(a[0], "/usr/bin/bwrap");
        assert!(a.contains(&"--unshare-net".into()), "網が切れていない: {a:?}");
        assert!(a.contains(&"--die-with-parent".into()));
        // net を許したときだけ網が通る
        let c2 = caged_python_with(Cage::Bwrap, py, &d, &[], true).unwrap();
        assert!(!args_of(&c2).contains(&"--unshare-net".into()));
    }

    /// ソケットの置き場は読み書きで見せる(`--bind` で並ぶ)。
    /// 無い場所は黙って飛ばす — 置き場がまだ無い機械で bwrap が落ちない
    #[test]
    fn bwrap_sandbox_exposes_the_socket_dir_read_write() {
        let d = PathBuf::from("/tmp/jo-py-2");
        let py = std::path::Path::new("python3");
        // /tmp は --tmpfs と HOME にも出るので、別の実在する場所で見る
        let sock = std::env::current_dir().unwrap();
        let c = caged_python_open(Cage::Bwrap, py, &d, &[], std::slice::from_ref(&sock), false).unwrap();
        let a = args_of(&c);
        let s = sock.to_string_lossy().to_string();
        let i = a.iter().position(|x| *x == s).expect("置き場が並んでいない");
        assert_eq!(a[i - 1], "--bind", "読み書きで見せていない: {a:?}");
        assert_eq!(a[i + 1], s);
        // 無い場所は飛ばす
        let c2 = caged_python_open(
            Cage::Bwrap,
            py,
            &d,
            &[],
            &[PathBuf::from("/nonexistent/officework-sock")],
            false,
        )
        .unwrap();
        assert!(!args_of(&c2).iter().any(|x| x.contains("nonexistent")));
    }

    /// 組めない種類は試すまでもなく偽
    #[test]
    fn probing_no_cage_is_false() {
        assert!(!probe_cage(Cage::None));
    }

    #[test]
    fn flatpak_sandbox_uses_the_official_nested_api() {
        // Flatpak の中では bwrap の入れ子が動かない — flatpak-spawn --sandbox
        let d = PathBuf::from("/x/sandbox/jo-udf-9");
        let py = std::path::Path::new("python3");
        let c = caged_python_with(Cage::Flatpak, py, &d, &[], false).unwrap();
        let a = args_of(&c);
        assert_eq!(a[0], "flatpak-spawn");
        assert!(a.contains(&"--sandbox".into()), "{a:?}");
        assert!(
            a.contains(&"--sandbox-expose=jo-udf-9".into()),
            "作業場が expose されていない: {a:?}"
        );
        assert!(a.contains(&"--no-network".into()), "網が切れていない: {a:?}");
        assert!(!args_of(&caged_python_with(Cage::Flatpak, py, &d, &[], true).unwrap())
            .contains(&"--no-network".into()));
        // サンドボックスが組めなければ None(「実行しない」と言うのは呼ぶ側)
        assert!(caged_python_with(Cage::None, py, &d, &[], false).is_none());
    }

    #[test]
    fn def_name_counted_only_at_column_zero() {
        let src = "def 集計(r):\n    def _中(x):\n        pass\ndef _隠し(x):\n    pass\ndef 倍(x): ...\n";
        assert_eq!(def_names(src), vec!["集計", "倍"]);
    }

    #[test]
    fn ribbon_declaration_read_without_running() {
        let src = "リボン = {\"札\": \"月次の締め\", \"絵\": \"py-list\"}\n\nprint(1)\n";
        let kv = decl_dict(src).unwrap();
        assert_eq!(kv, vec![("札".into(), "月次の締め".into()), ("絵".into(), "py-list".into())]);
        // 英語の綴りと ' の引用も受ける
        let en = "ribbon = {'label': 'Month end', 'tab': 'マクロ'}\n";
        assert_eq!(
            decl_dict(en).unwrap(),
            vec![("label".into(), "Month end".into()), ("tab".into(), "マクロ".into())]
        );
        // 名乗りが無ければ None(置き忘れをボタンにしない)
        assert!(decl_dict("def 走る():\n    pass\n").is_none());
        // 名前の一部が「リボン」で終わるだけの変数は拾わない
        assert!(decl_dict("横リボン = {\"札\": \"x\"}\n").is_some());
        assert!(decl_dict("設定 = {\"札\": \"x\"}\n").is_none());
    }

    fn ribbon_found(tag: &str, files: &[(&str, &str)]) -> (std::path::PathBuf, entry::Found) {
        let d = std::env::temp_dir().join(format!("owtest-ribbon-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("macros")).unwrap();
        let mut toml = String::from("[project.entry-points.\"officework.ribbon\"]\n");
        for (name, src) in files {
            std::fs::write(d.join(format!("macros/{name}.py")), src).unwrap();
            toml.push_str(&format!("\"{name}\" = \"macros.{name}:main\"\n"));
        }
        std::fs::write(d.join("pyproject.toml"), toml).unwrap();
        let f = entry::discover(Some(&d), &[]);
        (d, f)
    }

    #[test]
    fn ribbon_declaration_gets_defaults() {
        let (d, f) = ribbon_found(
            "def",
            &[("締め", "リボン = {\"札\": \"月次の締め\"}\n"), ("名乗らない", "def main():\n    pass\n")],
        );
        let v = ribbon_decls(&f);
        assert_eq!(v.len(), 2, "every officework.ribbon entry is a button now");
        assert_eq!(v[0].name, "締め");
        assert_eq!(v[0].label, "月次の締め");
        assert_eq!(v[0].tab, "Plugins", "the tab is Plugins unless the file says otherwise");
        assert_eq!(v[0].icon, "", "アイコンは空 — 既定に落とすのは呼ぶ側(icons を知らない)");
        assert_eq!(v[1].label, "名乗らない", "without the dict the label is the entry name");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn ribbon_declaration_reads_both_new_and_old_keys() {
        // 「札・絵・段」は普通の言葉ではないので「ラベル・アイコン・タブ」に
        // 言い換えました(2026-08-21)。**既に書いた .py が動かなくなると
        // 困る**ので、古いキーも読み続けます
        let (d, f) = ribbon_found(
            "keys",
            &[
                ("新しい", "リボン = {\"ラベル\": \"月次\", \"アイコン\": \"py-run\", \"タブ\": \"経理\"}\n"),
                ("古い", "リボン = {\"札\": \"年次\", \"絵\": \"py-list\", \"段\": \"経理\"}\n"),
                ("英語", "リボン = {\"label\": \"Monthly\", \"icon\": \"py-run\", \"tab\": \"Books\"}\n"),
            ],
        );
        let seen: Vec<_> = ribbon_decls(&f)
            .iter()
            .map(|r| (r.label.clone(), r.icon.clone(), r.tab.clone()))
            .collect();
        let want: Vec<(String, String, String)> = [
            ("月次", "py-run", "経理"),
            ("年次", "py-list", "経理"),
            ("Monthly", "py-run", "Books"),
        ]
        .iter()
        .map(|(a, b, c)| (a.to_string(), b.to_string(), c.to_string()))
        .collect();
        assert_eq!(seen, want, "3つの書き方が同じように読めます");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_folder_venv_wins() {
        // **開いているフォルダの .venv を最優先**(2026-08-24 発注者
        // 「zed と同じように作業ディレクトリー内の仮想環境を優先で」)。
        // 同じフォルダを JupyterLab とエディタと officework が見ているとき、
        // 3つとも同じ Python を使うのが期待される動きです
        let d = std::env::temp_dir().join(format!("owtest-workdir-{}", std::process::id()));
        let bin = if cfg!(windows) { d.join(".venv/Scripts") } else { d.join(".venv/bin") };
        std::fs::create_dir_all(&bin).unwrap();
        let py = if cfg!(windows) { bin.join("python.exe") } else { bin.join("python") };
        std::fs::write(&py, b"").unwrap();

        // 綴りを教える前は、ここには当たりません
        super::set_work_dir(None);
        assert_ne!(super::find_python(), py, "教えていないのに綴りを見た");

        // 教えたら、いちばん強い
        super::set_work_dir(Some(d.clone()));
        assert_eq!(super::find_python(), py, "綴りの .venv を見ていない");

        // **JO_PYTHON はさらに強い**(現場で差し替えられる、の決め)
        super::set_work_dir(None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn finds_the_cert_bundle_on_the_machine() {
        let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // A Python that is shipped bakes in its own path, so the side that runs
        // it tells it the machine's bundle (hit on 2026-08-14 with the sample
        // weather forecast)
        match super::ca_bundle() {
            Some(p) => assert!(p.exists(), "在ると言った物が無い: {}", p.display()),
            None => eprintln!("この機械には既知の置き場に証明書の束が無い(飛ばす)"),
        }
        // 既に指されていれば触らない(利用者の設定が勝つ)
        unsafe { std::env::set_var("SSL_CERT_FILE", "/tmp/わたしの束.pem") };
        assert!(super::py_env().is_empty(), "利用者の設定を上書きしている");
        unsafe { std::env::remove_var("SSL_CERT_FILE") };
    }

    /// 環境変数はプロセス全体で1つなので、それを書き換えるテストは
    /// **同時に走らせない**。下の2つは SSL_CERT_FILE を取り合っていて、
    /// 片方が設定して消す隙間にもう片方が子を起こすと、子には何も渡らない。
    /// 2026-08-17 に CI で落ちた(手元では 10 回に1回ほどしか出ない)
    static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn cert_path_passes_to_child_processes() {
        let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // **実際に子を起こして確かめる。** py_env を書いただけでは、
        // run_with_timeout が渡し忘れていても気づけない(2026-08-14 に
        // 見本の天気予報が https で落ちて分かった穴)
        let Some(bundle) = super::ca_bundle() else {
            eprintln!("この機械に証明書の束が無い — 飛ばす");
            return;
        };
        unsafe { std::env::remove_var("SSL_CERT_FILE") };
        let mut c = std::process::Command::new("python3");
        c.args(["-c", "import os; print(os.environ.get('SSL_CERT_FILE', 'なし'))"]);
        match super::run_with_timeout(&mut c, 10) {
            Ok((true, out, _)) => assert_eq!(
                out.trim(),
                bundle.display().to_string(),
                "子に証明書の道が渡っていない"
            ),
            Ok((false, _, e)) => panic!("python3 が落ちた: {e}"),
            Err(_) => eprintln!("python3 が無い — 飛ばす"),
        }
    }
}


#[cfg(test)]
mod userns_tests {
    /// **bwrap の言い分から「名前空間の制限」を見分ける**(2026-09-05)。
    ///
    /// 実機で出た字をそのまま入れます(この機械の素の unconfined で出た物)。
    /// 関係のない失敗まで拾うと、直し方の案内が嘘になります
    #[test]
    fn the_userns_refusal_is_told_apart_from_other_failures() {
        assert!(super::userns_blocked(
            "bwrap: loopback: Failed RTM_NEWADDR: Operation not permitted\n"
        ));
        assert!(super::userns_blocked("bwrap: setting up uid map: Permission denied\n"));
        // 関係のない失敗
        assert!(!super::userns_blocked("Traceback (most recent call last):\n"));
        assert!(!super::userns_blocked("bwrap: execvp true: No such file or directory\n"));
        assert!(!super::userns_blocked(""));
    }
}
