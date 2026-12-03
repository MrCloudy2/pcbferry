//! ${VARIABLES} in KiCad paths (a 3D model's file), resolved from, in order: the environment, the
//! project's text variables, then the path variables in the user's KiCad settings (Preferences »
//! Configure Paths: `environment.vars` in kicad_common.json, in the settings folder of the KiCad
//! version that saved the board). ${KIPRJMOD} is the project's folder; ${KICADn_3RD_PARTY}
//! (packages KiCad's Plugin and Content Manager installs) defaults to its folder as in KiCad.

use crate::project::Project;
use serde_json::Value;
use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

#[derive(Debug, Default, Clone)]
pub struct PathVars {
    /// ${KIPRJMOD}
    pub project_dir: Option<PathBuf>,
    /// Look in this process's environment
    pub env: bool,
    /// The project's text variables
    pub project: HashMap<String, String>,
    /// The path variables of KiCad's settings
    pub settings: HashMap<String, String>,
    /// The kicad_common.json they come from
    pub settings_file: Option<PathBuf>,
    /// KiCad's folder for the user's own files, a folder per version inside (3rdparty in it)
    pub documents: Option<PathBuf>,
}

impl PathVars {
    /// For a board in `project_dir`: this process's environment, the project, and the settings
    /// of the KiCad version that saved the board ("9.0"; without one, the newest)
    pub fn new(project: Option<&Project>, version: Option<&str>, project_dir: &Path) -> Self {
        let env = |k: &str| std::env::var_os(k);
        let file = kicad_common(&env, std::env::consts::OS, version);
        PathVars {
            project_dir: Some(project_dir.to_path_buf()),
            env: true,
            project: project
                .map(|p| p.text_vars.iter().cloned().collect())
                .unwrap_or_default(),
            settings: file.as_deref().map(read_settings).unwrap_or_default(),
            settings_file: file,
            documents: documents_root(&env, std::env::consts::OS),
        }
    }

    /// A variable's value, if anything defines it
    pub fn get(&self, name: &str) -> Option<String> {
        if name == "KIPRJMOD" {
            if let Some(d) = &self.project_dir {
                return Some(d.to_string_lossy().into_owned());
            }
        }
        if self.env {
            if let Some(v) = std::env::var_os(name).filter(|v| !v.is_empty()) {
                return Some(v.to_string_lossy().into_owned());
            }
        }
        [&self.project, &self.settings]
            .into_iter()
            .find_map(|m| m.get(name).filter(|v| !v.is_empty()))
            .cloned()
            .or_else(|| self.third_party(name))
    }

    /// ${KICADn_3RD_PARTY} that nothing sets: as KiCad, another version's from the settings, else
    /// KiCad's default folder (DOCUMENTS/n.0/3rdparty, else the newest version's), if it exists
    fn third_party(&self, name: &str) -> Option<String> {
        let n: u32 = name
            .strip_prefix("KICAD")?
            .strip_suffix("_3RD_PARTY")?
            .parse()
            .ok()?;
        let mut set: Vec<(u32, &String)> = self
            .settings
            .iter()
            .filter(|(_, v)| !v.is_empty())
            .filter_map(|(k, v)| {
                let m = k.strip_prefix("KICAD")?.strip_suffix("_3RD_PARTY")?;
                Some((m.parse().ok()?, v))
            })
            .collect();
        set.sort_by_key(|a| std::cmp::Reverse(a.0));
        if let Some((_, v)) = set.first() {
            return Some(v.to_string());
        }
        let docs = self.documents.as_ref()?;
        let mut dirs = vec![docs.join(format!("{n}.0")).join("3rdparty")];
        let mut versions: Vec<((u32, u32), PathBuf)> = std::fs::read_dir(docs)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| Some((version_of(&e.file_name().to_string_lossy())?, e.path())))
            .collect();
        versions.sort_by_key(|a| std::cmp::Reverse(a.0));
        dirs.extend(versions.into_iter().map(|(_, d)| d.join("3rdparty")));
        dirs.into_iter()
            .find(|d| d.is_dir())
            .map(|d| d.to_string_lossy().into_owned())
    }

    /// `text` with each ${NAME} and $(NAME) replaced by its value (values may hold variables too);
    /// Err: the names nothing defines
    pub fn expand(&self, text: &str) -> Result<String, Vec<String>> {
        let mut unset = Vec::new();
        let s = self.expand_in(text, 0, &mut unset);
        if unset.is_empty() {
            Ok(s)
        } else {
            Err(unset)
        }
    }

    fn expand_in(&self, text: &str, depth: usize, unset: &mut Vec<String>) -> String {
        let mut out = String::new();
        let mut rest = text;
        while let Some(i) = rest.find('$') {
            out.push_str(&rest[..i]);
            let after = &rest[i + 1..];
            let close = match after.chars().next() {
                Some('{') => '}',
                Some('(') => ')',
                _ => {
                    out.push('$');
                    rest = after;
                    continue;
                }
            };
            let Some(j) = after.find(close) else {
                out.push_str(&rest[i..]);
                rest = "";
                break;
            };
            let name = &after[1..j];
            match self.get(name) {
                // A value naming itself, or a loop, stops somewhere
                Some(v) if depth < 8 => out.push_str(&self.expand_in(&v, depth + 1, unset)),
                Some(v) => out.push_str(&v),
                None => {
                    if !unset.iter().any(|u| u == name) {
                        unset.push(name.to_string());
                    }
                    out.push_str(&rest[i..i + 2 + j]);
                }
            }
            rest = &after[j + 1..];
        }
        out.push_str(rest);
        out
    }

    /// KiCad's 3D library wherever the settings put it: their KICADn_3DMODEL_DIR (newest
    /// first) and KISYS3DMOD. KiCad takes any of them for a ${KICADn_3DMODEL_DIR} of another
    /// version
    pub fn library_dirs(&self) -> Vec<PathBuf> {
        let mut v: Vec<(u32, &String)> = self
            .settings
            .iter()
            .filter(|(k, v)| is_library_var(k) && !v.is_empty())
            .map(|(k, v)| (library_version(k).unwrap_or(0), v))
            .collect();
        v.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(b.1)));
        v.into_iter()
            .filter_map(|(_, d)| self.expand(d).ok())
            .map(PathBuf::from)
            .collect()
    }
}

/// A settings folder's version: "9.0" -> (9, 0)
fn version_of(s: &str) -> Option<(u32, u32)> {
    let (a, b) = s.split_once('.')?;
    Some((a.parse().ok()?, b.parse().ok()?))
}

/// Where KiCad keeps the user's own files (libraries, 3rdparty), a folder per version inside:
/// $KICAD_DOCUMENTS_HOME/kicad, else Linux $XDG_DATA_HOME/kicad or ~/.local/share/kicad, macOS
/// and Windows ~/Documents/KiCad
pub fn documents_root(env: &dyn Fn(&str) -> Option<OsString>, os: &str) -> Option<PathBuf> {
    let set = |k: &str| env(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    let pretty = matches!(os, "windows" | "macos");
    let name = if pretty { "KiCad" } else { "kicad" };
    if let Some(d) = set("KICAD_DOCUMENTS_HOME") {
        return Some(d.join(name));
    }
    let base = match os {
        "windows" => set("USERPROFILE")?.join("Documents"),
        "macos" => set("HOME")?.join("Documents"),
        _ => set("XDG_DATA_HOME")
            .filter(|p| p.is_absolute())
            .or_else(|| set("HOME").map(|h| h.join(".local/share")))?,
    };
    Some(base.join(name))
}

fn library_version(name: &str) -> Option<u32> {
    name.strip_prefix("KICAD")?
        .strip_suffix("_3DMODEL_DIR")?
        .parse()
        .ok()
}

/// Whether a variable names KiCad's own 3D library: ${KICADn_3DMODEL_DIR}, ${KISYS3DMOD}
pub fn is_library_var(name: &str) -> bool {
    name == "KISYS3DMOD" || library_version(name).is_some()
}

/// Where KiCad keeps its settings, one folder per version inside: $KICAD_CONFIG_HOME, else
/// the platform's (Linux $XDG_CONFIG_HOME/kicad or ~/.config/kicad, and Flatpak KiCad's;
/// macOS ~/Library/Preferences/kicad; Windows %APPDATA%\kicad)
pub fn settings_roots(env: &dyn Fn(&str) -> Option<OsString>, os: &str) -> Vec<PathBuf> {
    let set = |k: &str| env(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Some(d) = set("KICAD_CONFIG_HOME") {
        return vec![d];
    }
    let home = set("HOME");
    match os {
        "windows" => set("APPDATA")
            .map(|d| d.join("kicad"))
            .into_iter()
            .collect(),
        "macos" => home
            .map(|h| h.join("Library/Preferences/kicad"))
            .into_iter()
            .collect(),
        _ => {
            let config = set("XDG_CONFIG_HOME")
                .filter(|p| p.is_absolute())
                .or_else(|| home.as_ref().map(|h| h.join(".config")));
            let flatpak = home.map(|h| h.join(".var/app/org.kicad.KiCad/config"));
            config
                .into_iter()
                .chain(flatpak)
                .map(|d| d.join("kicad"))
                .collect()
        }
    }
}

/// The kicad_common.json of KiCad `version` ("9.0"), else of the newest version there is
pub fn kicad_common(
    env: &dyn Fn(&str) -> Option<OsString>,
    os: &str,
    version: Option<&str>,
) -> Option<PathBuf> {
    let roots = settings_roots(env, os);
    if let Some(v) = version {
        for r in &roots {
            let f = r.join(v).join("kicad_common.json");
            if f.is_file() {
                return Some(f);
            }
        }
    }
    roots
        .iter()
        .filter_map(|r| std::fs::read_dir(r).ok())
        .flatten()
        .flatten()
        .filter_map(|e| {
            let v = version_of(&e.file_name().to_string_lossy())?;
            let f = e.path().join("kicad_common.json");
            f.is_file().then_some((v, f))
        })
        .max_by_key(|(v, _)| *v)
        .map(|(_, f)| f)
}

/// The path variables in a kicad_common.json (`environment.vars`); none if it can't be read
pub fn read_settings(file: &Path) -> HashMap<String, String> {
    let Ok(text) = std::fs::read_to_string(file) else {
        return HashMap::new();
    };
    let Ok(v) = serde_json::from_str::<Value>(&text) else {
        return HashMap::new();
    };
    v["environment"]["vars"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string())))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars(project: &[(&str, &str)], settings: &[(&str, &str)]) -> PathVars {
        let m = |l: &[(&str, &str)]| {
            l.iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect()
        };
        PathVars {
            project_dir: Some("/proj".into()),
            env: false,
            project: m(project),
            settings: m(settings),
            settings_file: None,
            documents: None,
        }
    }

    #[test]
    fn expands_from_project_then_settings() {
        let v = vars(
            &[("A", "/from-project")],
            &[("A", "/from-settings"), ("B", "${A}/b"), ("C", "$(B)/c")],
        );
        assert_eq!(v.expand("${A}/x.step").unwrap(), "/from-project/x.step");
        assert_eq!(v.expand("${B}/x.step").unwrap(), "/from-project/b/x.step");
        assert_eq!(v.expand("${C}/x").unwrap(), "/from-project/b/c/x");
        assert_eq!(v.expand("${KIPRJMOD}/m.step").unwrap(), "/proj/m.step");
        assert_eq!(v.expand("/abs/$x/y").unwrap(), "/abs/$x/y");
        assert_eq!(
            v.expand("${WE_3DMODEL_DIR}/L.step ${NOPE} ${WE_3DMODEL_DIR}"),
            Err(vec!["WE_3DMODEL_DIR".to_string(), "NOPE".to_string()])
        );
        // A loop ends
        let l = vars(&[("L", "${L}x")], &[]);
        assert!(l.expand("${L}").unwrap().ends_with("${L}xxxxxxxxx"));
    }

    #[test]
    fn the_environment_comes_first() {
        // PATH is set wherever the tests run
        let mut v = vars(&[("PATH", "/project")], &[]);
        assert_eq!(v.get("PATH").as_deref(), Some("/project"));
        v.env = true;
        assert_eq!(v.get("PATH"), std::env::var("PATH").ok());
    }

    #[test]
    fn library_dirs_newest_first() {
        let v = vars(
            &[],
            &[
                ("KICAD8_3DMODEL_DIR", "/k8"),
                ("KICAD10_3DMODEL_DIR", "/k10"),
                ("WE_3DMODEL_DIR", "/we"),
                ("KICAD9_3DMODEL_DIR", ""),
            ],
        );
        assert_eq!(
            v.library_dirs(),
            vec![PathBuf::from("/k10"), PathBuf::from("/k8")]
        );
        assert!(is_library_var("KICAD9_3DMODEL_DIR") && is_library_var("KISYS3DMOD"));
        assert!(!is_library_var("WE_3DMODEL_DIR") && !is_library_var("KICAD_3DMODEL_DIR"));
    }

    #[test]
    fn settings_folders_per_platform() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |k: &str| {
                pairs
                    .iter()
                    .find(|(n, _)| *n == k)
                    .map(|(_, v)| OsString::from(v))
            }
        };
        let home = env(&[
            ("HOME", "/home/u"),
            ("APPDATA", "C:\\Users\\u\\AppData\\Roaming"),
        ]);
        assert_eq!(
            settings_roots(&home, "linux"),
            vec![
                PathBuf::from("/home/u/.config/kicad"),
                PathBuf::from("/home/u/.var/app/org.kicad.KiCad/config/kicad")
            ]
        );
        assert_eq!(
            settings_roots(&home, "macos"),
            vec![PathBuf::from("/home/u/Library/Preferences/kicad")]
        );
        assert_eq!(
            settings_roots(&home, "windows"),
            vec![PathBuf::from("C:\\Users\\u\\AppData\\Roaming").join("kicad")]
        );
        let xdg = env(&[("HOME", "/home/u"), ("XDG_CONFIG_HOME", "/cfg")]);
        assert_eq!(
            settings_roots(&xdg, "linux")[0],
            PathBuf::from("/cfg/kicad")
        );
        let own = env(&[("HOME", "/home/u"), ("KICAD_CONFIG_HOME", "/mine")]);
        for os in ["linux", "macos", "windows"] {
            assert_eq!(settings_roots(&own, os), vec![PathBuf::from("/mine")]);
        }
    }

    #[test]
    fn third_party_as_kicad_has_it() {
        let dir = std::env::temp_dir().join(format!("k2a-pathvars-3rd-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("9.0/3rdparty")).unwrap();
        std::fs::create_dir_all(dir.join("10.0/3rdparty")).unwrap();
        std::fs::create_dir_all(dir.join("11.0")).unwrap();
        let mut v = vars(&[], &[]);
        v.documents = Some(dir.clone());
        let at = |p: &str| dir.join(p).to_string_lossy().into_owned();
        assert_eq!(v.get("KICAD9_3RD_PARTY"), Some(at("9.0/3rdparty")));
        // KiCad 8's folder isn't there: the newest that is
        assert_eq!(v.get("KICAD8_3RD_PARTY"), Some(at("10.0/3rdparty")));
        assert_eq!(v.get("KICAD_3RD_PARTY"), None);
        // One the settings set, for any version
        v.settings.insert("KICAD10_3RD_PARTY".into(), "/pcm".into());
        assert_eq!(v.get("KICAD9_3RD_PARTY").as_deref(), Some("/pcm"));
        let _ = std::fs::remove_dir_all(&dir);

        let env = |k: &str| (k == "HOME").then(|| OsString::from("/home/u"));
        assert_eq!(
            documents_root(&env, "linux"),
            Some(PathBuf::from("/home/u/.local/share/kicad"))
        );
        assert_eq!(
            documents_root(&env, "macos"),
            Some(PathBuf::from("/home/u/Documents/KiCad"))
        );
        let env = |k: &str| (k == "KICAD_DOCUMENTS_HOME").then(|| OsString::from("/d"));
        assert_eq!(
            documents_root(&env, "linux"),
            Some(PathBuf::from("/d/kicad"))
        );
    }

    #[test]
    fn the_matching_version_else_the_newest() {
        let dir = std::env::temp_dir().join(format!("k2a-pathvars-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (ver, var) in [("8.0", "/k8"), ("9.0", "/k9"), ("10.0", "/k10")] {
            std::fs::create_dir_all(dir.join(ver)).unwrap();
            std::fs::write(
                dir.join(ver).join("kicad_common.json"),
                format!(r#"{{"environment": {{"show_warning_dialog": false, "vars": {{"WE": "{var}", "N": null}}}}}}"#),
            )
            .unwrap();
        }
        std::fs::create_dir_all(dir.join("9.99")).unwrap(); // no settings in it
        let d = dir.clone().into_os_string();
        let env = move |k: &str| (k == "KICAD_CONFIG_HOME").then(|| d.clone());
        let file = |v| kicad_common(&env, "linux", v).unwrap();
        assert_eq!(file(Some("9.0")), dir.join("9.0/kicad_common.json"));
        assert_eq!(file(Some("7.0")), dir.join("10.0/kicad_common.json"));
        assert_eq!(file(None), dir.join("10.0/kicad_common.json"));
        let s = read_settings(&file(Some("8.0")));
        assert_eq!(s.len(), 1);
        assert_eq!(s["WE"], "/k8");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
