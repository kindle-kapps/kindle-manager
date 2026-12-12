use crate::{
    background,
    device::{file_name, quote, remote, DeviceTransport, Mode, Ssh},
    fail,
    jobs::Work,
    library::{component, ext},
    lua::{self, Values},
    App, Result, Shared,
};
use chrono::Local;
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    path::PathBuf,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

const READER: &str = "koreader/settings.reader.lua";
const GESTURES: &str = "koreader/settings/gestures.lua";
const FOOTER: &[&str] = &[
    "time",
    "battery",
    "pages_left",
    "chapter_time_to_read",
    "book_time_to_read",
    "page_progress",
    "percentage",
    "wifi_status",
    "book_title",
    "book_chapter",
    "all_at_once",
    "hide_empty_generators",
];
const GLOBAL: &[&str] = &[
    "night_mode",
    "cre_font",
    "home_dir",
    "page_turns_tap_zones",
    "full_refresh_count",
    "night_full_refresh_count",
    "screensaver_type",
    "screensaver_show_message",
    "screensaver_img_background",
];
const GESTURE_ACTIONS: &[&str] = &[
    "increase_font",
    "decrease_font",
    "next_page",
    "prev_page",
    "toggle_night_mode",
    "show_menu",
    "full_refresh",
    "toggle_wifi",
];

pub fn stamp() -> String {
    format!(
        "{}-{}",
        Local::now().format("%Y%m%d-%H%M%S"),
        &uuid::Uuid::new_v4().simple().to_string()[..5]
    )
}

fn read_table(device: &dyn DeviceTransport, name: &str, optional: bool) -> Result<Values> {
    let (parent, _) = name.rsplit_once('/').unwrap();
    if optional && !device.list(parent)?.iter().any(|entry| entry.path == name) {
        return Ok(Values::new());
    }
    lua::eval(&device.read(name, 6 * 1024 * 1024)?)
}

fn settings(device: &dyn DeviceTransport) -> Result<Values> {
    let reader = read_table(device, READER, false)?;
    let gestures = read_table(device, GESTURES, true)?;
    let mut values = Values::new();
    for key in GLOBAL {
        values.insert(
            (*key).into(),
            reader.get(*key).cloned().unwrap_or(Value::Null),
        );
    }
    for key in FOOTER {
        values.insert(
            format!("footer.{key}"),
            reader
                .get("footer")
                .and_then(|footer| footer.get(*key))
                .cloned()
                .unwrap_or(Value::Null),
        );
    }
    if let Some(gestures) = gestures.get("gesture_reader").and_then(Value::as_object) {
        for (key, entry) in gestures {
            if let Some(actions) = entry.as_object() {
                let action = if actions.len() == 1 {
                    actions.keys().next().unwrap().clone()
                } else if actions.is_empty() {
                    String::new()
                } else {
                    format!(
                        "Personalizado ({})",
                        actions.keys().cloned().collect::<Vec<_>>().join(", ")
                    )
                };
                values.insert(format!("gesture.{key}"), Value::String(action));
            }
        }
    }
    Ok(values)
}

fn normalize(changes: &Values) -> Result<()> {
    if changes.len() > 150 {
        return Err(fail("Hay demasiados cambios en una sola operación."));
    }
    for (key, value) in changes {
        let valid = match key.as_str() {
            "night_mode" | "screensaver_show_message" => value.is_boolean(),
            "cre_font" => value
                .as_str()
                .is_some_and(|s| s.chars().count() <= 150 && !s.chars().any(char::is_control)),
            "home_dir" => value.as_str().is_some_and(|s| {
                s == "/mnt/us/documents"
                    || s.strip_prefix("/mnt/us/documents/")
                        .is_some_and(|p| crate::device::clean(p).is_ok())
            }),
            "page_turns_tap_zones" => value.as_str().is_some_and(|s| {
                ["default", "left_right", "top_bottom", "bottom_top"].contains(&s)
            }),
            "full_refresh_count" | "night_full_refresh_count" => {
                value.as_i64().is_some_and(|n| (0..=200).contains(&n))
            }
            "screensaver_type" => value.as_str().is_some_and(|s| {
                [
                    "cover",
                    "document_cover",
                    "random_image",
                    "disable",
                    "image_file",
                    "message",
                    "readingprogress",
                ]
                .contains(&s)
            }),
            "screensaver_img_background" => value
                .as_str()
                .is_some_and(|s| ["none", "white", "black"].contains(&s)),
            _ if key.starts_with("footer.") => FOOTER.contains(&&key[7..]) && value.is_boolean(),
            _ if key.starts_with("gesture.") => {
                let gesture = &key[8..];
                !gesture.is_empty()
                    && gesture.len() < 100
                    && gesture
                        .bytes()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
                    && value
                        .as_str()
                        .is_some_and(|s| s.is_empty() || GESTURE_ACTIONS.contains(&s))
            }
            _ => false,
        };
        if !valid {
            return Err(fail(format!("El valor de «{key}» no es válido.")));
        }
    }
    Ok(())
}

#[derive(Serialize, Debug)]
pub struct Change {
    key: String,
    before: Value,
    after: Value,
}

fn diff(before: &Values, changes: &Values) -> Result<Vec<Change>> {
    normalize(changes)?;
    Ok(changes
        .iter()
        .filter_map(|(key, value)| {
            let previous = before.get(key).unwrap_or(&Value::Null);
            (previous != value).then(|| Change {
                key: key.clone(),
                before: previous.clone(),
                after: value.clone(),
            })
        })
        .collect())
}

#[tauri::command]
pub async fn read_settings(app: Shared<'_>, mode: Mode) -> std::result::Result<Values, String> {
    background(app, move |app| settings(app.transport(mode)?.as_ref())).await
}

#[tauri::command]
pub async fn preview_settings(
    app: Shared<'_>,
    mode: Mode,
    changes: Values,
) -> std::result::Result<Vec<Change>, String> {
    background(app, move |app| {
        diff(&settings(app.transport(mode)?.as_ref())?, &changes)
    })
    .await
}

fn action_value(action: &str) -> Value {
    if action.is_empty() {
        return json!({});
    }
    let value = if action == "increase_font" || action == "decrease_font" {
        json!(1)
    } else {
        json!(true)
    };
    let mut map = serde_json::Map::new();
    map.insert(action.into(), value);
    Value::Object(map)
}

fn updates(changes: &[Change]) -> Result<(String, String)> {
    let mut reader = String::new();
    let mut gestures = String::new();
    for change in changes {
        let key = change.key.as_str();
        if let Some(key) = key.strip_prefix("gesture.") {
            let value = action_value(change.after.as_str().unwrap_or(""));
            gestures.push_str(&format!(
                "t.gesture_reader[{}] = {}\n",
                lua::string(key),
                lua::literal(&value)?
            ));
        } else if let Some(key) = key.strip_prefix("footer.") {
            reader.push_str(&format!(
                "t.footer[{}] = {}\n",
                lua::string(key),
                lua::literal(&change.after)?
            ));
        } else {
            reader.push_str(&format!(
                "t[{}] = {}\n",
                lua::string(key),
                lua::literal(&change.after)?
            ));
        }
    }
    Ok((reader, gestures))
}

fn lua_script(changes: &[Change], backup: &str) -> Result<(String, Vec<&'static str>)> {
    let (reader, gestures) = updates(changes)?;
    let mut script = String::from(
        r#"
package.path = "/mnt/us/koreader/frontend/?.lua;/mnt/us/koreader/common/?.lua;" .. package.path
local dump = require("dump")
local changes = {}
local function prepare(path, modify)
    local f = io.open(path, "r")
    local value = {}
    if f then
        f:close()
        value = dofile(path)
        assert(type(value) == "table")
    end
    modify(value)
    local temporary = path .. ".tmp"
    local out = assert(io.open(temporary, "w"))
    assert(out:write("return ", dump(value), "\n"))
    assert(out:close())
    local compiled = assert(loadfile(temporary))
    assert(type(compiled()) == "table")
    table.insert(changes, {target = path, temp = temporary})
end
"#,
    );
    let mut targets = Vec::new();
    if !reader.is_empty() {
        targets.push(READER);
        script.push_str(&format!(
            "prepare('/mnt/us/{READER}', function(t)\nt.footer = t.footer or {{}}\n{reader}end)\n"
        ));
    }
    if !gestures.is_empty() {
        targets.push(GESTURES);
        script.push_str(&format!("prepare('/mnt/us/{GESTURES}', function(t)\nt.gesture_reader = t.gesture_reader or {{}}\n{gestures}end)\n"));
    }
    script.push_str("for _, change in ipairs(changes) do\n  assert(os.rename(change.temp, change.target))\nend\n");
    script.push_str(&format!("-- Copia de seguridad: {backup}\n"));
    Ok((script, targets))
}

const RESTART: &str = r#"
  if [ -f /etc/upstart/koreader_autostart.conf ] && [ ! -e /mnt/us/NO_KOREADER_AUTOSTART ]; then
    stop koreader_autostart >/dev/null 2>&1 || true
    start koreader_autostart >/dev/null 2>&1
  else
    # Lanzado desde KUAL: el koreader.sh anterior sigue vivo un momento tras matar luajit
    # y devuelve la interfaz de Amazon. Esperar a que termine evita dos instancias.
    n=20
    # ps del Kindle no muestra argumentos y el lanzador corre como /var/tmp/koreader.sh: mirar /proc.
    wrapper() {
      for c in /proc/[0-9]*/cmdline; do
        tr '\000' ' ' < "$c" 2>/dev/null | grep -q 'koreader[.]sh' && return 0
      done
      return 1
    }
    while wrapper && [ "$n" -gt 0 ]; do sleep 1; n=$((n - 1)); done
    nohup /bin/sh /mnt/us/koreader/koreader.sh --kual </dev/null >/dev/null 2>&1 &
  fi
"#;

pub fn offline_transaction(
    app: &App,
    ssh: &Arc<Ssh>,
    content: &str,
    files: &[(&str, &[u8])],
    work: &Work,
) -> Result<()> {
    let stage = format!(".kindle-manager/{}", uuid::Uuid::new_v4().simple());
    ssh.mkdir(&stage)?;
    for (name, data) in files {
        work.check()?;
        ssh.write(&format!("{stage}/{name}"), data, false)?;
    }
    let runner = format!("{stage}/run.sh");
    let marker = format!("{stage}/result");
    let absolute = format!("/mnt/us/{stage}");
    let script = format!(
        r#"#!/bin/sh
set -e
stage={stage}
stopped=0
finish() {{
  rc=$?
  trap - EXIT
  if [ "$stopped" = 1 ]; then
    (
      {restart}
    ) || rc=77
  fi
  # Limpieza: conserva las 5 transacciones terminadas más recientes y las 10 copias
  # más recientes de cada ajuste creadas por la app (nombre .bak-AAAAMMDD-HHMMSS-xxxxx).
  ( cd /mnt/us/.kindle-manager &&
    ls -dt [0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f]*/ 2>/dev/null | tail -n +6 |
      while read -r d; do [ -f "$d/result" ] && rm -rf "$d"; done
    for f in /mnt/us/koreader/settings.reader.lua /mnt/us/koreader/settings/gestures.lua; do
      ls -t "$f".bak-[0-9][0-9][0-9][0-9][0-9][0-9][0-9][0-9]-[0-9][0-9][0-9][0-9][0-9][0-9]-* 2>/dev/null | tail -n +11 |
        while read -r b; do rm -f "$b"; done
    done ) || true
  printf '%s\n' "$rc" > "$stage/result"
  sync
  exit "$rc"
}}
trap finish EXIT
trap 'exit 130' HUP INT TERM
test -r /mnt/us/koreader/koreader.sh
stopped=1
pids=$(pidof luajit || true)
if [ -n "$pids" ]; then
  kill -TERM $pids || true
  left=15
  while pidof luajit >/dev/null 2>&1 && [ "$left" -gt 0 ]; do
    sleep 1
    left=$((left - 1))
  done
  pids=$(pidof luajit || true)
  [ -z "$pids" ] || kill -9 $pids
fi
sleep 1
if pidof luajit >/dev/null 2>&1; then stopped=0; exit 78; fi
cd /mnt/us/koreader
{content}
"#,
        stage = quote(&absolute),
        restart = RESTART
    );
    ssh.write(&runner, script.replace('\r', "").as_bytes(), false)?;
    ssh.exec(
        &format!(
            "sh -n {} && command -v nohup >/dev/null && {{ nohup sh {} </dev/null > {} 2>&1 & }}",
            remote(&runner)?,
            remote(&runner)?,
            remote(&format!("{stage}/log"))?
        ),
        1024,
        5,
    )?;
    // Let the detached transaction reach a terminal state even if the SSH server stops.
    let started = Instant::now();
    let ip = ssh.ip;
    let pin = app.data.join("kindle-host-key");
    let key = crate::device::key_path()?;
    while started.elapsed() < Duration::from_secs(75) {
        let _ = work.update("Esperando a que KOReader vuelva a abrirse…".into(), 1, 2);
        thread::sleep(Duration::from_secs(2));
        let live = app
            .wifi()
            .ok()
            .filter(|s| s.ip == ip && s.exec("true", 50, 2).is_ok())
            .or_else(|| {
                let _guard = app.discovery.lock().unwrap();
                let connected = Arc::new(Ssh::connect(ip, &key, &pin, app.runtime.clone()).ok()?);
                *app.ssh.lock().unwrap() = Some(connected.clone());
                Some(connected)
            });
        if let Some(live) = live {
            let result = live
                .read(&marker, 24)
                .ok()
                .map(|bytes| String::from_utf8_lossy(&bytes).trim().to_owned());
            if let Some(result) = result {
                if result != "0" {
                    return Err(fail(if result == "77" {
                        "La operación terminó, pero KOReader no se pudo abrir. Ábrelo desde KUAL."
                    } else {
                        "KOReader no pudo aplicar los cambios. Revisa las copias de seguridad de los ajustes."
                    }));
                }
                if live.exec("pidof luajit", 128, 2).is_ok() {
                    return Ok(());
                }
            }
        }
    }
    Err(fail("Se envió la operación al Kindle, pero no se pudo comprobar el resultado. Abre KOReader y reactiva SSH antes de revisar los ajustes."))
}

fn backup_shell(target: &str, backup: &str) -> String {
    let p = quote(&format!("/mnt/us/{target}"));
    let b = quote(&format!("/mnt/us/{target}.bak-{backup}"));
    format!("if [ -f {p} ]; then cp -p {p} {b}; fi\n")
}

fn rollback_shell(target: &str, backup: &str) -> String {
    let p = quote(&format!("/mnt/us/{target}"));
    let b = quote(&format!("/mnt/us/{target}.bak-{backup}"));
    format!("rm -f {p}.tmp\nif [ -f {b} ]; then cp -p {b} {p}; else rm -f {p}; fi\n")
}

fn sim_write(device: &dyn DeviceTransport, changes: &[Change], backup: &str) -> Result<()> {
    let mut reader = read_table(device, READER, false)?;
    let mut gestures = read_table(device, GESTURES, true)?;
    let mut modified_reader = false;
    let mut modified_gestures = false;
    for change in changes {
        if let Some(key) = change.key.strip_prefix("gesture.") {
            if gestures
                .get("gesture_reader")
                .is_none_or(|v| !v.is_object())
            {
                gestures.insert("gesture_reader".into(), json!({}));
            }
            gestures.get_mut("gesture_reader").unwrap()[key] =
                action_value(change.after.as_str().unwrap_or(""));
            modified_gestures = true;
        } else if let Some(key) = change.key.strip_prefix("footer.") {
            if reader.get("footer").is_none_or(|v| !v.is_object()) {
                reader.insert("footer".into(), json!({}));
            }
            reader.get_mut("footer").unwrap()[key] = change.after.clone();
            modified_reader = true;
        } else {
            reader.insert(change.key.clone(), change.after.clone());
            modified_reader = true;
        }
    }
    let mut modified = Vec::new();
    if modified_reader {
        modified.push((READER, lua::serialize(&reader)?));
    }
    if modified_gestures {
        modified.push((GESTURES, lua::serialize(&gestures)?));
    }
    let mut original = Vec::new();
    for (target, _) in &modified {
        let previous = device.read(target, 6 * 1024 * 1024).ok();
        if let Some(data) = &previous {
            device.write(&format!("{target}.bak-{backup}"), data, false)?;
        }
        original.push(previous);
    }
    for (i, (target, data)) in modified.iter().enumerate() {
        if let Err(error) = device.write(target, data, true) {
            for ((previous_target, _), previous) in modified[..i].iter().zip(&original) {
                if let Some(data) = previous {
                    let _ = device.write(previous_target, data, true);
                } else {
                    let _ = device.remove_file(previous_target);
                }
            }
            return Err(error);
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn apply_settings(
    app: Shared<'_>,
    mode: Mode,
    changes: Values,
    expected: Values,
    confirmed: bool,
) -> std::result::Result<String, String> {
    background(app, move |app| {
        if !confirmed {
            return Err(fail("Confirma el cierre temporal de KOReader."));
        }
        normalize(&changes)?;
        let weak = Arc::downgrade(&app);
        app.jobs
            .start(mode, "Guardar ajustes de KOReader".into(), move |work| {
                let app = weak
                    .upgrade()
                    .ok_or_else(|| fail("La aplicación se cerró."))?;
                let _guard = app.mutations.lock().unwrap();
                let device = app.transport(mode)?;
                let current = settings(device.as_ref())?;
                let changes = diff(&current, &changes)?;
                if changes
                    .iter()
                    .any(|change| expected.get(&change.key) != Some(&change.before))
                {
                    return Err(fail(
                        "Los ajustes cambiaron desde la vista previa. Vuelve a revisar el resumen.",
                    ));
                }
                if changes.is_empty() {
                    return Ok(());
                }
                let backup = stamp();
                if mode == Mode::Simulator {
                    return sim_write(device.as_ref(), &changes, &backup);
                }
                let ssh = app.wifi()?;
                let (script, targets) = lua_script(&changes, &backup)?;
                let mut shell = targets
                    .iter()
                    .map(|target| backup_shell(target, &backup))
                    .collect::<String>();
                shell.push_str("if ! LD_LIBRARY_PATH=libs ./luajit \"$stage/change.lua\"; then\n");
                for target in targets {
                    shell.push_str(&rollback_shell(target, &backup));
                }
                shell.push_str("exit 79\nfi\nsync\n");
                offline_transaction(
                    &app,
                    &ssh,
                    &shell,
                    &[("change.lua", script.as_bytes())],
                    work,
                )
            })
    })
    .await
}

#[derive(Serialize)]
pub struct Backup {
    id: String,
    files: Vec<String>,
}

#[tauri::command]
pub async fn setting_backups(
    app: Shared<'_>,
    mode: Mode,
) -> std::result::Result<Vec<Backup>, String> {
    background(app, move |app| {
        let device = app.transport(mode)?;
        let mut backups: std::collections::BTreeMap<String, Vec<String>> = Default::default();
        for path in [READER, GESTURES] {
            let (folder, filename) = path.rsplit_once('/').unwrap();
            let prefix = format!("{filename}.bak-");
            for entry in device.list(folder)? {
                if let Some(id) = entry.name.strip_prefix(&prefix) {
                    backups.entry(id.into()).or_default().push(filename.into());
                }
            }
        }
        Ok(backups
            .into_iter()
            .rev()
            .map(|(id, files)| Backup { id, files })
            .collect())
    })
    .await
}

#[tauri::command]
pub async fn restore_settings(
    app: Shared<'_>,
    mode: Mode,
    id: String,
    confirmed: bool,
) -> std::result::Result<String, String> {
    background(app, move |app| {
        if !confirmed {
            return Err(fail("Confirma la restauración de los ajustes."));
        }
        component(&id)?;
        let weak = Arc::downgrade(&app);
        app.jobs
            .start(mode, "Restaurar ajustes de KOReader".into(), move |work| {
                let app = weak
                    .upgrade()
                    .ok_or_else(|| fail("La aplicación se cerró."))?;
                let _guard = app.mutations.lock().unwrap();
                let device = app.transport(mode)?;
                let backup = stamp();
                let mut files = Vec::new();
                for target in [READER, GESTURES] {
                    let path = format!("{target}.bak-{id}");
                    if let Ok(data) = device.read(&path, 6 * 1024 * 1024) {
                        lua::eval(&data)?;
                        files.push((target, path, data));
                    }
                }
                if files.is_empty() {
                    return Err(fail("No se encontró la copia seleccionada."));
                }
                if mode == Mode::Simulator {
                    for (target, _, data) in &files {
                        if let Ok(previous) = device.read(target, 6 * 1024 * 1024) {
                            device.write(&format!("{target}.bak-{backup}"), &previous, false)?;
                        }
                        device.write(target, data, true)?;
                    }
                    return Ok(());
                }
                let ssh = app.wifi()?;
                let mut shell = files
                    .iter()
                    .map(|(target, _, _)| backup_shell(target, &backup))
                    .collect::<String>();
                shell.push_str("if ! (\n");
                for (target, path, _) in &files {
                    let target = quote(&format!("/mnt/us/{target}"));
                    shell.push_str(&format!(
                        "cp {} {target}.tmp && mv {target}.tmp {target} &&\n",
                        remote(path)?
                    ));
                }
                shell.push_str("true\n); then\n");
                for (target, _, _) in &files {
                    shell.push_str(&rollback_shell(target, &backup));
                }
                shell.push_str("exit 79\nfi\nsync\n");
                offline_transaction(&app, &ssh, &shell, &[], work)
            })
    })
    .await
}

#[derive(Serialize)]
pub struct Asset {
    name: String,
    enabled: bool,
}

#[tauri::command]
pub async fn list_assets(
    app: Shared<'_>,
    mode: Mode,
    patches: bool,
) -> std::result::Result<Vec<Asset>, String> {
    background(app, move |app| {
        let folder = if patches {
            "koreader/patches"
        } else {
            "koreader/fonts"
        };
        let device = app.transport(mode)?;
        if !device
            .list("koreader")?
            .iter()
            .any(|item| item.path == folder && item.directory)
        {
            return Ok(Vec::new());
        }
        let mut files = device
            .list(folder)?
            .into_iter()
            .filter(|item| !item.directory)
            .filter_map(|item| {
                let name = item.name;
                let enabled = !name.ends_with(".disabled");
                let valid = if patches {
                    name.ends_with(".lua") || name.ends_with(".lua.disabled")
                } else {
                    ["ttf", "otf"].contains(&ext(&name).as_str())
                };
                valid.then_some(Asset { name, enabled })
            })
            .collect::<Vec<_>>();
        files.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        Ok(files)
    })
    .await
}

#[tauri::command]
pub async fn upload_asset(
    app: Shared<'_>,
    mode: Mode,
    paths: Vec<PathBuf>,
    patches: bool,
) -> std::result::Result<String, String> {
    background(app, move |app| {
        let weak = Arc::downgrade(&app);
        app.jobs.start(mode, if patches { "Subir parches".into() } else { "Subir fuentes".into() }, move |work| {
            let app = weak.upgrade().ok_or_else(|| fail("La aplicación se cerró."))?;
            let device = app.transport(mode)?;
            let folder = if patches { "koreader/patches" } else { "koreader/fonts" };
            device.mkdir(folder)?;
            for (i, path) in paths.iter().enumerate() {
                let name = component(path.file_name().and_then(|s| s.to_str()).unwrap_or(""))?;
                work.update(name.into(), i as u64, paths.len() as u64)?;
                let meta = std::fs::symlink_metadata(path)?;
                if crate::device::link(&meta) || !meta.is_file() || meta.len() > 64 * 1024 * 1024 { return Err(fail("Selecciona un archivo local de menos de 64 MB.")); }
                let mut bytes = std::fs::read(path)?;
                if patches {
                    if ext(name) != "lua" || !name.split_once('-').is_some_and(|(priority, _)| priority.parse::<u8>().is_ok_and(|value| value <= 9)) {
                        return Err(fail("El parche necesita un prefijo de prioridad, por ejemplo 2-nombre.lua."));
                    }
                    bytes.retain(|byte| *byte != b'\r');
                    let lua = lua::state()?;
                    lua.load(&bytes).set_mode(mlua::ChunkMode::Text).into_function().map_err(|e| fail(format!("El parche contiene un error de Lua: {e}")))?;
                } else if !["ttf", "otf"].contains(&ext(name).as_str()) || !matches!(bytes.get(..4), Some(b"OTTO" | b"\0\x01\0\0" | b"true" | b"ttcf")) {
                    return Err(fail("El archivo no es una fuente TTF u OTF válida."));
                }
                device.write_from(&format!("{folder}/{name}"), &mut bytes.as_slice(), bytes.len() as u64, false, &mut |_| work.check())?;
            }
            Ok(())
        })
    }).await
}

#[tauri::command]
pub async fn toggle_patch(
    app: Shared<'_>,
    mode: Mode,
    name: String,
) -> std::result::Result<(), String> {
    background(app, move |app| {
        component(&name)?;
        let next = if let Some(enabled) = name.strip_suffix(".lua.disabled") {
            format!("{enabled}.lua")
        } else if name.ends_with(".lua") {
            format!("{name}.disabled")
        } else {
            return Err(fail("El nombre no corresponde a un parche de KOReader."));
        };
        app.transport(mode)?.rename(
            &format!("koreader/patches/{name}"),
            &format!("koreader/patches/{}", file_name(&next)),
        )
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lua_roundtrip_and_semantic_diff() {
        let init = lua::eval(br#"return { night_mode = false, footer = { time = true }, cre_font = "Fuente O'Neil" }"#).unwrap();
        assert_eq!(lua::eval(&lua::serialize(&init).unwrap()).unwrap(), init);
        assert!(lua::eval(b"return io.open('file')").is_err());
        assert!(lua::eval(b"while true do end").is_err());
        let current = Values::from([
            ("night_mode".into(), json!(false)),
            ("footer.time".into(), json!(true)),
        ]);
        let changes = Values::from([
            ("night_mode".into(), json!(true)),
            ("footer.time".into(), json!(true)),
        ]);
        let diff = diff(&current, &changes).unwrap();
        assert_eq!(diff.len(), 1);
        assert_eq!(diff[0].before, json!(false));
        assert_eq!(diff[0].after, json!(true));
        let (script, files) = lua_script(&diff, "test").unwrap();
        assert_eq!(files, vec![READER]);
        assert!(script.contains(r#"t["night_mode"] = true"#));
        assert!(diff[0].key == "night_mode");
    }
}
