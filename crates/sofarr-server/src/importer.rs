//! Import of finished downloads into the library: pick the video, name it, move it.

use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

use anyhow::Context;
use sofarr_core::naming::{self, NamingConfig, NamingInput};
use sofarr_db::{Movie, MovieFile};

use crate::file_ops;

const VIDEO_EXTENSIONS: &[&str] = &[
    "mkv", "mp4", "m4v", "avi", "m2ts", "ts", "wmv", "mov", "mpg", "mpeg", "webm",
];

/// Whether a file has a video extension.
pub fn is_video(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| VIDEO_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

/// Media-management settings that matter for importing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImportSettings {
    /// Old files go here instead of being deleted (empty: delete).
    pub recycle_bin: Option<PathBuf>,
    /// Refuse imports that leave less free space (MB); 0 disables the check.
    pub minimum_free_space_mb: u64,
    pub skip_free_space_check: bool,
}

impl ImportSettings {
    /// Reads `config_mediamanagement.json`.
    pub fn from_json(value: Option<&serde_json::Value>) -> Self {
        let Some(v) = value else {
            return Self::default();
        };
        Self {
            recycle_bin: v["recycleBin"]
                .as_str()
                .filter(|p| !p.trim().is_empty())
                .map(PathBuf::from),
            minimum_free_space_mb: v["minimumFreeSpaceWhenImporting"].as_u64().unwrap_or(0),
            skip_free_space_check: v["skipFreeSpaceCheckWhenImporting"]
                .as_bool()
                .unwrap_or(false),
        }
    }
}

/// The main video of a download: the largest video file that is not a sample.
pub fn find_video(dir: &Path) -> anyhow::Result<PathBuf> {
    find_videos(dir)?
        .into_iter()
        .next()
        .with_context(|| format!("keine Videodatei in {}", dir.display()))
}

/// All video files of a download that are neither samples nor trailers, largest first.
pub fn find_videos(dir: &Path) -> anyhow::Result<Vec<PathBuf>> {
    if dir.is_file() {
        return Ok(vec![dir.to_path_buf()]);
    }
    let mut videos: Vec<(u64, PathBuf)> = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        for entry in
            fs::read_dir(&current).with_context(|| format!("{} nicht lesbar", current.display()))?
        {
            let entry = entry?;
            let path = entry.path();
            let meta = entry.metadata()?;
            // Trailers are never the video (spec trailers AC-07).
            if meta.is_dir() {
                if !crate::trailers::is_trailer_folder(&entry.file_name().to_string_lossy()) {
                    stack.push(path);
                }
            } else if is_video(&path) && !crate::trailers::has_trailer_suffix(&path) {
                videos.push((meta.len(), path));
            }
        }
    }
    videos.sort_by_key(|v| std::cmp::Reverse(v.0));
    let is_sample = |p: &Path| {
        p.file_stem().and_then(|s| s.to_str()).is_some_and(|s| {
            s.to_ascii_lowercase()
                .split(['.', '-', '_', ' '])
                .any(|t| t == "sample")
        })
    };
    Ok(videos
        .into_iter()
        .filter(|(_, p)| !is_sample(p))
        .map(|(_, p)| p)
        .collect())
}

/// Deletes what is left of a download folder after the import, unless a video is
/// still in it (e.g. an episode of a pack no grab asked for). Returns whether it went.
pub fn remove_leftovers(download: &Path) -> anyhow::Result<bool> {
    if !download.is_dir() {
        return Ok(false);
    }
    if !find_videos(download)?.is_empty() {
        return Ok(false);
    }
    fs::remove_dir_all(download)
        .with_context(|| format!("{} nicht löschbar", download.display()))?;
    Ok(true)
}

/// Path of `path` below `base` as stored in the library: always `/`-separated, like the
/// relative paths imported from Radarr/Sonarr, independent of the host OS. A path outside
/// `base` is returned unchanged.
pub fn relative_path(base: &Path, path: &Path) -> String {
    match path.strip_prefix(base) {
        Ok(rel) => rel
            .components()
            .map(|c| c.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/"),
        Err(_) => path.to_string_lossy().into_owned(),
    }
}

/// Naming input for a release of a movie; the `{MediaInfo…}` parts come from the file's
/// media info where it knows them, otherwise from the release name.
pub fn naming_input(
    movie: &Movie,
    release_title: &str,
    quality: &str,
    media: Option<&sofarr_mediainfo::MediaInfo>,
) -> NamingInput {
    let parsed = sofarr_parser::parse(release_title);
    let parts = crate::media::NamingParts::of(media);
    NamingInput {
        title: movie.title.clone(),
        title_de: movie.title_de.clone(),
        original_title: movie.original_title.clone(),
        year: movie.year,
        quality: Some(quality.to_owned()),
        revision: parsed.revision,
        release_group: parsed.release_group,
        edition: parsed.edition,
        media_info_simple: parts.simple(release_title),
        dynamic_range: parts.dynamic_range(release_title),
        imdb_id: movie.imdb_id.clone(),
        tmdb_id: Some(movie.tmdb_id),
        ..NamingInput::default()
    }
}

/// Folder of a movie that has none yet: root folder + folder format.
pub fn movie_folder(root: &Path, input: &NamingInput, naming: &NamingConfig) -> PathBuf {
    root.join(naming::format(&naming.movie_folder_format, input, naming))
}

/// Where a release ends up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportPlan {
    pub source: PathBuf,
    pub destination: PathBuf,
    /// The files being replaced: several when a double episode replaces two files.
    pub old_files: Vec<PathBuf>,
}

pub fn plan(
    movie: &Movie,
    release_title: &str,
    quality: &str,
    download: &Path,
    naming: &NamingConfig,
    media: Option<&sofarr_mediainfo::MediaInfo>,
) -> anyhow::Result<ImportPlan> {
    let source = find_video(download)?;
    let extension = source
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("mkv")
        .to_ascii_lowercase();
    let stem = if naming.rename_movies {
        naming::format(
            &naming.standard_movie_format,
            &naming_input(movie, release_title, quality, media),
            naming,
        )
    } else {
        source
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(release_title)
            .to_owned()
    };
    anyhow::ensure!(
        !movie.path.is_empty(),
        "Film {} hat keinen Ordner",
        movie.title
    );
    let folder = PathBuf::from(&movie.path);
    Ok(ImportPlan {
        source,
        destination: folder.join(format!("{stem}.{extension}")),
        old_files: movie
            .file
            .iter()
            .map(|f| folder.join(&f.relative_path))
            .collect(),
    })
}

/// Free space (MB) on the file system of `path` or its nearest existing ancestor.
pub fn free_space_mb(path: &Path) -> Option<u64> {
    let existing = path.ancestors().find(|p| p.exists())?;
    // Space available to the (unprivileged) process, like `f_bavail` on Unix.
    fs4::available_space(existing)
        .ok()
        .map(|bytes| bytes / (1024 * 1024))
}

/// Name the new video has in the target folder until the old files are out of the way;
/// not a video name, so a disk scan ignores one that a crash left behind.
fn staged_path(destination: &Path) -> anyhow::Result<PathBuf> {
    let name = destination.file_name().context("Ziel ohne Namen")?;
    Ok(destination.with_file_name(format!(".{}.sofarr-part", name.to_string_lossy())))
}

/// Brings the video next to its destination. Returns whether the source is still there
/// (copied across file systems instead of moved).
fn stage(source: &Path, staged: &Path) -> anyhow::Result<bool> {
    match fs::rename(source, staged) {
        Ok(()) => Ok(false),
        Err(e) if e.kind() == ErrorKind::CrossesDevices => {
            if let Err(e) = fs::copy(source, staged) {
                let _ = fs::remove_file(staged);
                return Err(e).with_context(|| format!("{} nicht kopierbar", source.display()));
            }
            Ok(true)
        }
        Err(e) => Err(e).with_context(|| {
            format!(
                "{} nicht verschiebbar nach {}",
                source.display(),
                staged.display()
            )
        }),
    }
}

/// Moves the files to the recycle bin or deletes them where none is set. On a failure
/// the files already in the bin go back.
fn retire(files: &[PathBuf], bin: Option<&Path>) -> anyhow::Result<()> {
    let mut recycled: Vec<(&Path, PathBuf)> = Vec::new();
    for old in files {
        let result = match bin {
            Some(bin) => recycle(old, bin).map(|target| recycled.push((old, target))),
            None => {
                fs::remove_file(old).with_context(|| format!("{} nicht löschbar", old.display()))
            }
        };
        if let Err(e) = result {
            for (from, target) in recycled.iter().rev() {
                if let Err(e) = file_ops::move_file(target, from) {
                    tracing::warn!(file = %target.display(), error = %e, "file not moved back from the recycle bin");
                }
            }
            return Err(e);
        }
    }
    Ok(())
}

/// Moves a file to the recycle bin under a free name; returns where it is now.
fn recycle(old: &Path, bin: &Path) -> anyhow::Result<PathBuf> {
    fs::create_dir_all(bin).with_context(|| format!("{} nicht anlegbar", bin.display()))?;
    let target =
        file_ops::free_in_bin(&bin.join(old.file_name().context("alte Datei ohne Namen")?));
    file_ops::move_file(old, &target)
        .with_context(|| format!("{} nicht in den Papierkorb verschiebbar", old.display()))?;
    Ok(target)
}

/// Carries out a plan; returns the size of the imported file.
pub fn execute(plan: &ImportPlan, settings: &ImportSettings) -> anyhow::Result<u64> {
    let size = fs::metadata(&plan.source)
        .with_context(|| format!("{} nicht lesbar", plan.source.display()))?
        .len();
    let folder = plan.destination.parent().context("Ziel ohne Ordner")?;
    if !settings.skip_free_space_check
        && settings.minimum_free_space_mb > 0
        && let Some(free) = free_space_mb(folder)
    {
        let after = free.saturating_sub(size / (1024 * 1024));
        anyhow::ensure!(
            after >= settings.minimum_free_space_mb,
            "zu wenig Speicherplatz: nach dem Import blieben {after} MB, verlangt sind {} MB",
            settings.minimum_free_space_mb
        );
    }
    fs::create_dir_all(folder).with_context(|| format!("{} nicht anlegbar", folder.display()))?;
    // The new video is complete in the target folder before an old file goes: a failed
    // copy leaves the library as it was (spec download-import AC-10).
    let staged = staged_path(&plan.destination)?;
    let copied = stage(&plan.source, &staged)?;
    let bin = settings.recycle_bin.as_deref();
    let mut old_files: Vec<PathBuf> = Vec::new();
    for old in &plan.old_files {
        // The final rename replaces a file of the same name (spec download-import, edge
        // cases).
        if *old != plan.destination && old.exists() && !old_files.contains(old) {
            old_files.push(old.clone());
        }
    }
    let placed = retire(&old_files, bin).and_then(|()| {
        fs::rename(&staged, &plan.destination)
            .with_context(|| format!("{} nicht anlegbar", plan.destination.display()))
    });
    if let Err(e) = placed {
        let undone = if copied {
            fs::remove_file(&staged)
        } else {
            fs::rename(&staged, &plan.source)
        };
        if let Err(e) = undone {
            tracing::warn!(file = %staged.display(), error = %e, "staged file not taken back");
        }
        return Err(e);
    }
    if copied && let Err(e) = fs::remove_file(&plan.source) {
        tracing::warn!(file = %plan.source.display(), error = %e, "imported file not removed from the download");
    }
    Ok(size)
}

/// The library record of an imported file.
pub fn imported_file(
    plan: &ImportPlan,
    size: u64,
    release_title: &str,
    quality: &str,
    score: i32,
) -> MovieFile {
    let parsed = sofarr_parser::parse(release_title);
    MovieFile {
        relative_path: plan
            .destination
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_owned(),
        size,
        quality: quality.to_owned(),
        revision_version: parsed.revision.version,
        revision_real: parsed.revision.real,
        release_group: parsed.release_group,
        scene_name: Some(release_title.to_owned()),
        custom_format_score: score,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sofarr-import-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("dir");
        dir
    }

    #[test]
    fn relative_paths_use_slashes() {
        let base = Path::new("lib").join("Kleine Insel");
        let file = base.join("Staffel 01").join("Kleine Insel - S01E02.mkv");
        assert_eq!(
            relative_path(&base, &file),
            "Staffel 01/Kleine Insel - S01E02.mkv"
        );
        assert_eq!(relative_path(&base, &base.join("film.mkv")), "film.mkv");
    }

    fn movie(path: &Path, file: Option<&str>) -> Movie {
        Movie {
            id: 1,
            tmdb_id: 1,
            imdb_id: None,
            title: "Kleiner Garten".to_owned(),
            original_title: None,
            title_de: Some("Der kleine Garten".to_owned()),
            year: Some(2019),
            runtime_minutes: 100,
            original_language: None,
            monitored: true,
            quality_profile_id: 1,
            path: path.to_string_lossy().into_owned(),
            radarr_id: None,
            alternative_titles: vec![],
            availability: sofarr_db::Availability::default(),
            tags: vec![],
            file: file.map(|f| MovieFile {
                relative_path: f.to_owned(),
                size: 1,
                quality: "WEBDL-1080p".to_owned(),
                revision_version: 1,
                revision_real: 0,
                release_group: None,
                scene_name: None,
                custom_format_score: 0,
            }),
        }
    }

    #[test]
    fn imports_and_replaces_old_file() {
        let root = temp_dir("upgrade");
        let download = root.join("downloads/Der.kleine.Garten.2019.German.1080p.BluRay.x264-GRP");
        fs::create_dir_all(download.join("Sample")).expect("dl");
        fs::write(download.join("grp-garten.mkv"), vec![0u8; 2048]).expect("video");
        fs::write(
            download.join("Sample/grp-garten-sample.mkv"),
            vec![0u8; 4096],
        )
        .expect("sample");
        fs::write(download.join("grp-garten.nfo"), b"nfo").expect("nfo");
        let library = root.join("movies/Der kleine Garten (2019)");
        fs::create_dir_all(&library).expect("lib");
        fs::write(library.join("alt.mkv"), b"old").expect("old");

        let naming = NamingConfig {
            standard_movie_format: "{Movie CleanTitle:DE} ({Release Year}) {Quality.Full}{.MediaInfo.Simple}{-Release Group}".to_owned(),
            ..NamingConfig::default()
        };
        let title = "Der.kleine.Garten.2019.German.1080p.BluRay.x264-GRP";
        let plan = plan(
            &movie(&library, Some("alt.mkv")),
            title,
            "Bluray-1080p",
            &download,
            &naming,
            None,
        )
        .expect("plan");
        assert_eq!(plan.source, download.join("grp-garten.mkv"));
        assert_eq!(
            plan.destination,
            library.join("Der kleine Garten (2019) Bluray-1080p.x264-GRP.mkv")
        );
        let bin = root.join("recycle");
        let settings = ImportSettings {
            recycle_bin: Some(bin.clone()),
            ..ImportSettings::default()
        };
        let size = execute(&plan, &settings).expect("execute");
        assert_eq!(size, 2048);
        assert!(plan.destination.exists());
        assert!(!plan.source.exists());
        assert!(bin.join("alt.mkv").exists());
        assert!(!library.join("alt.mkv").exists());

        let record = imported_file(&plan, size, title, "Bluray-1080p", 50);
        assert_eq!(record.release_group.as_deref(), Some("GRP"));
        let _ = fs::remove_dir_all(&root);
    }

    /// Spec download-import AC-07: every replaced file goes to the bin, also one with the
    /// name of the new file, and nothing already in the bin is overwritten.
    #[test]
    fn recycles_every_replaced_file_under_a_free_name() {
        let root = temp_dir("recycle-all");
        let (library, bin) = (root.join("lib"), root.join("bin"));
        fs::create_dir_all(&library).expect("lib");
        fs::create_dir_all(&bin).expect("bin");
        fs::write(root.join("new.mkv"), b"new").expect("new");
        fs::write(library.join("film.mkv"), b"old film").expect("old");
        fs::write(library.join("second.mkv"), b"old second").expect("old");
        fs::write(bin.join("film.mkv"), b"older film").expect("bin");
        let plan = ImportPlan {
            source: root.join("new.mkv"),
            destination: library.join("neu.mkv"),
            old_files: vec![library.join("film.mkv"), library.join("second.mkv")],
        };
        let settings = ImportSettings {
            recycle_bin: Some(bin.clone()),
            ..ImportSettings::default()
        };
        execute(&plan, &settings).expect("execute");
        let read = |p: PathBuf| fs::read(p).expect("file");
        assert_eq!(read(library.join("neu.mkv")), b"new");
        assert_eq!(read(bin.join("film.mkv")), b"older film");
        assert_eq!(read(bin.join("film (1).mkv")), b"old film");
        assert_eq!(read(bin.join("second.mkv")), b"old second");
        assert_eq!(fs::read_dir(&library).expect("lib").count(), 1);
        let _ = fs::remove_dir_all(&root);
    }

    /// Spec download-import AC-10: a failure leaves the library and the download as they were.
    #[test]
    fn a_failed_import_keeps_the_old_file_and_the_download() {
        let root = temp_dir("failed");
        let library = root.join("lib");
        fs::create_dir_all(&library).expect("lib");
        fs::write(root.join("new.mkv"), b"new").expect("new");
        fs::write(library.join("old.mkv"), b"old").expect("old");
        // A file where the recycle bin should be: the old file cannot go there.
        fs::write(root.join("bin"), b"").expect("bin");
        let plan = ImportPlan {
            source: root.join("new.mkv"),
            destination: library.join("film.mkv"),
            old_files: vec![library.join("old.mkv")],
        };
        let settings = ImportSettings {
            recycle_bin: Some(root.join("bin")),
            ..ImportSettings::default()
        };
        assert!(execute(&plan, &settings).is_err());
        assert_eq!(fs::read(library.join("old.mkv")).expect("old"), b"old");
        assert_eq!(fs::read(root.join("new.mkv")).expect("new"), b"new");
        assert_eq!(fs::read_dir(&library).expect("lib").count(), 1);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn removes_leftovers_without_videos() {
        let root = temp_dir("leftovers");
        let done = root.join("done");
        fs::create_dir_all(done.join("Sample")).expect("dir");
        fs::write(done.join("a.nfo"), b"nfo").expect("nfo");
        fs::write(done.join("Sample/a-sample.mkv"), b"s").expect("sample");
        let busy = root.join("busy");
        fs::create_dir_all(&busy).expect("dir");
        fs::write(busy.join("Show.S01E09.mkv"), b"v").expect("video");
        assert!(remove_leftovers(&done).expect("remove"));
        assert!(!done.exists());
        assert!(!remove_leftovers(&busy).expect("keep"));
        assert!(busy.exists());
        let _ = fs::remove_dir_all(&root);
    }

    /// Spec trailers AC-07: a trailer is never the video of a download or a folder.
    #[test]
    fn trailers_are_never_the_video() {
        let root = temp_dir("trailers");
        let movie = root.join("Heat (1995)");
        fs::create_dir_all(movie.join("trailers")).expect("dir");
        fs::create_dir_all(movie.join("Season 01/Trailers")).expect("dir");
        fs::write(movie.join("Heat (1995).mkv"), vec![0u8; 100]).expect("video");
        for name in [
            "trailers/Heat (1995) - Trailer (Deutsch).mkv",
            "Season 01/Trailers/big.mkv",
            "Heat (1995)-trailer.mkv",
            "Heat (1995).Trailer.mp4",
            "Heat (1995)_trailer.webm",
        ] {
            fs::write(movie.join(name), vec![0u8; 5000]).expect("trailer");
        }
        assert_eq!(
            find_videos(&movie).expect("videos"),
            [movie.join("Heat (1995).mkv")]
        );
        assert_eq!(
            find_video(&movie).expect("video"),
            movie.join("Heat (1995).mkv")
        );
        // A name that only contains "trailer" is a video.
        fs::write(movie.join("Trailer Park Boys.mkv"), vec![0u8; 50]).expect("video");
        assert_eq!(find_videos(&movie).expect("videos").len(), 2);
        // Only trailers left: no video, the leftovers go.
        let download = root.join("download");
        fs::create_dir_all(download.join("trailers")).expect("dir");
        fs::write(download.join("trailers/t.mkv"), b"t").expect("trailer");
        fs::write(download.join("x-trailer.mkv"), b"t").expect("trailer");
        assert!(find_video(&download).is_err());
        assert!(remove_leftovers(&download).expect("remove"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn free_space_check_refuses() {
        let root = temp_dir("space");
        fs::write(root.join("a.mkv"), b"x").expect("video");
        let plan = ImportPlan {
            source: root.join("a.mkv"),
            destination: root.join("lib/a.mkv"),
            old_files: Vec::new(),
        };
        let settings = ImportSettings {
            minimum_free_space_mb: u64::MAX / 2,
            ..ImportSettings::default()
        };
        assert!(execute(&plan, &settings).is_err());
        assert!(plan.source.exists(), "nothing moved");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn rename_setting_and_extension_case() {
        let root = temp_dir("rename-off");
        let download = root.join("dl");
        fs::create_dir_all(&download).expect("dl");
        fs::write(download.join("grp-garten.MKV"), vec![0u8; 64]).expect("video");
        let library = root.join("lib");
        let title = "Der.kleine.Garten.2019.German.1080p.BluRay.x264-GRP";
        let renamed = plan(
            &movie(&library, None),
            title,
            "Bluray-1080p",
            &download,
            &NamingConfig::default(),
            None,
        )
        .expect("plan");
        assert_eq!(
            renamed.destination,
            library.join("Kleiner Garten (2019) Bluray-1080p.mkv")
        );
        assert!(renamed.old_files.is_empty());
        // Without renaming the file keeps its own name; the extension is lower case.
        let naming = NamingConfig {
            rename_movies: false,
            ..NamingConfig::default()
        };
        let kept = plan(
            &movie(&library, None),
            title,
            "Bluray-1080p",
            &download,
            &naming,
            None,
        )
        .expect("plan");
        assert_eq!(kept.destination, library.join("grp-garten.mkv"));
        // A movie without a folder cannot be imported.
        assert!(
            plan(
                &movie(Path::new(""), None),
                title,
                "Bluray-1080p",
                &download,
                &naming,
                None
            )
            .is_err()
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn folder_for_new_movies() {
        let naming = NamingConfig {
            movie_folder_format: "{Movie TitleFirstCharacter:DE}/{Movie Title:DE} ({Release Year})"
                .to_owned(),
            ..NamingConfig::default()
        };
        let m = movie(Path::new(""), None);
        let input = naming_input(&m, "x", "Unknown", None);
        assert_eq!(
            movie_folder(Path::new("/data/media/movies"), &input, &naming),
            PathBuf::from("/data/media/movies/K/Der kleine Garten (2019)")
        );
    }

    #[test]
    fn reads_settings() {
        let s = ImportSettings::from_json(Some(&serde_json::json!({
            "recycleBin": "", "minimumFreeSpaceWhenImporting": 50000,
            "skipFreeSpaceCheckWhenImporting": false
        })));
        assert_eq!(s.recycle_bin, None);
        assert_eq!(s.minimum_free_space_mb, 50000);
    }
}
