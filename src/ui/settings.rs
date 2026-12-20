//! Explicit UI preferences and their on-disk representation. The collector
//! never reads this file or receives its contents.

mod user;

use std::{
    collections::BTreeSet,
    env,
    fs::{self, OpenOptions},
    io::{self, Read, Write},
    os::unix::fs::OpenOptionsExt as _,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::{config::MetricSelection, ui::overview_state::OverviewPanel};
use user::FileUser;

const VERSION: u32 = 2;
const MAX_BYTES: usize = 64 * 1024;

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Preferences {
    pub(super) metrics: MetricSelection,
    pub(super) spaced: bool,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub(super) overview_folded: BTreeSet<OverviewPanel>,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub(super) overview_history_off: BTreeSet<OverviewPanel>,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub(super) cpu_folded: BTreeSet<String>,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub(super) gpu_folded: BTreeSet<String>,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub(super) memory_folded: BTreeSet<String>,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub(super) soc_folded: BTreeSet<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Document {
    version: u32,
    #[serde(default)]
    preferences: Preferences,
}

#[derive(Deserialize)]
struct Version {
    version: u32,
}

/// Where to find preferences and whose credentials to use for filesystem I/O.
#[derive(Clone)]
pub(super) struct SettingsFile {
    path: PathBuf,
    user: FileUser,
}

/// Startup resolves the path once. Read failures leave defaults in effect, but
/// a save can still be retried if the file or directory is fixed externally.
#[derive(Clone)]
pub(crate) struct StartupSettings {
    pub(super) preferences: Preferences,
    pub(super) file: Result<SettingsFile, String>,
    pub(super) notice: String,
}

impl StartupSettings {
    pub(crate) fn load(metrics: Option<MetricSelection>) -> Self {
        let file = (|| {
            let (user, home) = FileUser::resolve()?;
            let xdg = env::var_os("XDG_CONFIG_HOME");
            let path = config_path(xdg.as_deref().map(Path::new), home.as_deref())?;
            Ok(SettingsFile { path, user })
        })();
        Self::from_file(file, metrics)
    }

    fn from_file(file: io::Result<SettingsFile>, metrics: Option<MetricSelection>) -> Self {
        let loaded = match &file {
            Ok(file) => file.load().map_err(|error| error.to_string()),
            Err(error) => Err(error.to_string()),
        };
        let (mut preferences, notice) = match loaded {
            Ok(prefs) => (prefs, String::new()),
            Err(error) => (Preferences::default(), format!("Settings ignored: {error}")),
        };
        if let Some(metrics) = metrics {
            preferences.metrics = metrics;
        }
        Self {
            preferences,
            file: file.map_err(|error| error.to_string()),
            notice,
        }
    }

    #[cfg(test)]
    pub(super) fn at_path(path: PathBuf) -> Self {
        Self::at_path_with_metrics(path, None)
    }

    #[cfg(test)]
    pub(super) fn at_path_with_metrics(path: PathBuf, metrics: Option<MetricSelection>) -> Self {
        Self::from_file(
            Ok(SettingsFile {
                path,
                user: FileUser::Current,
            }),
            metrics,
        )
    }
}

fn config_path(xdg: Option<&Path>, home: Option<&Path>) -> io::Result<PathBuf> {
    let base = if let Some(xdg) = xdg.filter(|path| path.is_absolute()) {
        xdg.to_owned()
    } else {
        home.filter(|path| path.is_absolute())
            .ok_or_else(|| io::Error::other("no absolute home directory"))?
            .join(".config")
    };
    Ok(base.join("pumas/config.toml"))
}

impl SettingsFile {
    fn load(&self) -> io::Result<Preferences> {
        let path = self.path.clone();
        self.user.with_credentials(move || read(&path))
    }

    pub(super) fn save(self, preferences: Preferences) -> io::Result<()> {
        let contents = toml::to_string(&Document {
            version: VERSION,
            preferences,
        })
        .map_err(|_| io::Error::other("could not encode settings"))?;
        if contents.len() > MAX_BYTES {
            return Err(io::Error::other("settings file too large"));
        }
        self.user
            .with_credentials(move || write(&self.path, &contents))
    }
}

fn read(path: &Path) -> io::Result<Preferences> {
    // Do not follow a symlink at the final path (an atomic save would replace
    // it instead of updating its target), and don't block opening a FIFO.
    let file = match OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
    {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Preferences::default()),
        Err(error) => return Err(error),
    };
    if !file.metadata()?.is_file() {
        return Err(io::Error::other("settings path is not a regular file"));
    }
    let mut bytes = Vec::new();
    file.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > MAX_BYTES {
        return Err(io::Error::other("settings file too large"));
    }
    let invalid = |_| io::Error::new(io::ErrorKind::InvalidData, "invalid settings TOML");
    let contents = std::str::from_utf8(&bytes).map_err(|_| invalid(()))?;
    // Check the version before decoding fields, so a newer schema gets a
    // useful diagnostic instead of looking like a corrupted settings file.
    let version = toml::from_str::<Version>(contents)
        .map_err(|_| invalid(()))?
        .version;
    if !(1..=VERSION).contains(&version) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "unsupported settings version",
        ));
    }
    let doc: Document = toml::from_str(contents).map_err(|_| invalid(()))?;
    Ok(doc.preferences)
}

fn write(path: &Path, contents: &str) -> io::Result<()> {
    // Don't overwrite a malformed or newer settings file, including one that
    // appeared after startup. Let users fix or move it and retry Ctrl+S.
    read(path)?;
    let parent = path.parent().expect("resolved settings file has a parent");
    fs::create_dir_all(parent)?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    tmp.write_all(contents.as_bytes())?;
    tmp.as_file().sync_all()?;
    tmp.persist(path).map_err(|error| error.error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::{MetadataExt as _, symlink};

    use super::*;

    #[test]
    fn absolute_xdg_overrides_home_and_relative_paths_do_not() {
        let home = Path::new("/Users/example");
        let xdg = Path::new("/custom");
        assert_eq!(
            config_path(Some(xdg), None).unwrap(),
            xdg.join("pumas/config.toml")
        );
        for xdg in [None, Some(Path::new("")), Some(Path::new("relative"))] {
            assert_eq!(
                config_path(xdg, Some(home)).unwrap(),
                home.join(".config/pumas/config.toml")
            );
        }
        assert!(config_path(None, None).is_err());
        assert!(config_path(None, Some(Path::new("relative"))).is_err());
    }

    #[test]
    fn settings_round_trip_and_replace_with_private_permissions() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("pumas/config.toml");
        let loaded = StartupSettings::at_path(path.clone());
        assert_eq!(loaded.preferences, Preferences::default());
        assert!(loaded.notice.is_empty());
        assert!(!path.exists());
        let file = loaded.file.unwrap();
        let mut prefs = Preferences {
            metrics: "cpu,memory".parse().unwrap(),
            spaced: true,
            overview_folded: [OverviewPanel::GpuAne].into(),
            overview_history_off: [OverviewPanel::Package].into(),
            cpu_folded: ["P1-Cluster".into()].into(),
            gpu_folded: ["frequencies".into()].into(),
            memory_folded: ["vm".into()].into(),
            soc_folded: ["soc".into()].into(),
        };
        file.clone().save(prefs.clone()).unwrap();
        assert_eq!(file.load().unwrap(), prefs);
        assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o600);
        prefs.spaced = false;
        file.clone().save(prefs.clone()).unwrap();
        assert_eq!(file.load().unwrap(), prefs);
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
    }

    #[test]
    fn metric_selection_resolves_cli_then_saved_then_default_without_writing() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.toml");
        let load = |cli| StartupSettings::at_path_with_metrics(path.clone(), cli);
        let all = MetricSelection::default();
        let cpu = "cpu".parse().unwrap();
        let memory = "memory".parse().unwrap();
        for (cli, expected) in [(None, all), (Some(cpu), cpu)] {
            assert_eq!(load(cli).preferences.metrics, expected);
        }
        assert!(!path.exists());

        let legacy = "version = 1\n[preferences]\nspaced = true\n";
        fs::write(&path, legacy).unwrap();
        assert_eq!(load(None).preferences.metrics, all);
        let prefs = load(Some(memory)).preferences;
        assert!(prefs.spaced);
        assert_eq!(prefs.metrics, memory);
        assert_eq!(fs::read_to_string(&path).unwrap(), legacy);

        load(None).file.unwrap().save(prefs).unwrap();
        let saved = fs::read_to_string(&path).unwrap();
        assert!(saved.starts_with("version = 2\n"));
        assert!(saved.contains("metrics = \"memory\""));
        for (cli, expected) in [(None, memory), (Some(cpu), cpu), (Some(all), all)] {
            assert_eq!(load(cli).preferences.metrics, expected);
        }
        assert_eq!(fs::read_to_string(&path).unwrap(), saved);
    }

    #[test]
    fn invalid_or_newer_settings_are_ignored_and_not_erased() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.toml");
        for (contents, expected) in [
            ("version = [", "invalid settings TOML"),
            (
                "version = 1\n[preferences]\nspaced = 'maybe'",
                "invalid settings TOML",
            ),
            (
                "version = 1\n[preferences]\nunknown = true",
                "invalid settings TOML",
            ),
            (
                "version = 2\n[preferences]\nmetrics = ''",
                "invalid settings TOML",
            ),
            (
                "version = 2\n[preferences]\nmetrics = 'all,cpu'",
                "invalid settings TOML",
            ),
            (
                "version = 2\n[preferences]\nmetrics = 'invalid'",
                "invalid settings TOML",
            ),
            (
                "version = 3\nnewer_setting = true",
                "unsupported settings version",
            ),
        ] {
            fs::write(&path, contents).unwrap();
            let loaded = StartupSettings::at_path(path.clone());
            assert_eq!(loaded.preferences, Preferences::default());
            assert!(loaded.notice.contains(expected), "{}", loaded.notice);
            let err = loaded
                .file
                .unwrap()
                .save(Preferences::default())
                .unwrap_err();
            assert_eq!(err.to_string(), expected);
            assert_eq!(fs::read_to_string(&path).unwrap(), contents);
        }
        fs::remove_file(&path).unwrap();
        StartupSettings::at_path(path)
            .file
            .unwrap()
            .save(Preferences::default())
            .unwrap();
    }

    #[test]
    #[ignore = "requires running the compiled test binary through sudo"]
    fn sudo_save_uses_the_invoking_users_filesystem_credentials() {
        let (user, home) = FileUser::resolve().unwrap();
        let FileUser::Invoker(uid, _) = user else {
            panic!("run this test through sudo");
        };
        // Any setup or cleanup of the user's temporary directory also runs as
        // the invoking user. A cleanup guard must not remove user paths as root.
        let dir = user
            .with_credentials(move || tempfile::tempdir_in(home.unwrap()))
            .unwrap();
        let file = SettingsFile {
            path: dir.path().join("pumas/config.toml"),
            user,
        };
        let perms = (|| {
            file.clone().save(Preferences::default())?;
            file.load()?;
            user.with_credentials(move || fs::metadata(file.path))
        })();
        user.with_credentials(move || dir.close()).unwrap();
        assert_eq!(perms.unwrap().uid(), uid);
        // SAFETY: geteuid has no preconditions; the caller must remain root.
        assert_eq!(unsafe { libc::geteuid() }, 0);
    }

    #[test]
    fn refuses_oversized_files_and_symlinks() {
        let tmp = tempfile::tempdir().unwrap();
        let target = tmp.path().join("target");
        fs::write(&target, vec![b' '; MAX_BYTES + 1]).unwrap();
        assert_eq!(
            read(&target).unwrap_err().to_string(),
            "settings file too large"
        );
        let path = tmp.path().join("config.toml");
        symlink(&target, &path).unwrap();
        let loaded = StartupSettings::at_path(path.clone());
        assert!(!loaded.notice.is_empty());
        assert!(loaded.file.unwrap().save(Preferences::default()).is_err());
        assert!(
            fs::symlink_metadata(&path)
                .unwrap()
                .file_type()
                .is_symlink()
        );
    }
}
