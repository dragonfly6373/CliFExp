use std::path::{Component, Path, PathBuf};

use directories::UserDirs;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaceIcon {
    Home,
    Desktop,
    Documents,
    Downloads,
    Pictures,
    Music,
    Videos,
    Projects,
    Filesystem,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub icon: PlaceIcon,
    pub label: String,
    pub path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Places {
    pub places: Vec<Place>,
    pub devices: Vec<Place>,
}

#[derive(Debug, Clone, Default)]
pub struct KnownDirs {
    pub home: Option<PathBuf>,
    pub desktop: Option<PathBuf>,
    pub documents: Option<PathBuf>,
    pub downloads: Option<PathBuf>,
    pub pictures: Option<PathBuf>,
    pub music: Option<PathBuf>,
    pub videos: Option<PathBuf>,
    pub projects: Option<PathBuf>,
}

impl KnownDirs {
    pub fn detect(home: Option<&Path>) -> Self {
        let user = UserDirs::new();
        let home = home
            .map(Path::to_path_buf)
            .or_else(|| user.as_ref().map(|u| u.home_dir().to_path_buf()));
        let projects = home.as_ref().and_then(|h| {
            ["projects", "Projects", "src", "code", "dev"]
                .iter()
                .map(|name| h.join(name))
                .find(|candidate| candidate.is_dir())
        });
        let pick = |f: fn(&UserDirs) -> Option<&Path>| user.as_ref().and_then(f).map(Path::to_path_buf);
        Self {
            desktop: pick(UserDirs::desktop_dir),
            documents: pick(UserDirs::document_dir),
            downloads: pick(UserDirs::download_dir),
            pictures: pick(UserDirs::picture_dir),
            music: pick(UserDirs::audio_dir),
            videos: pick(UserDirs::video_dir),
            projects,
            home,
        }
    }
}

pub fn build(dirs: &KnownDirs) -> Places {
    let candidates = [
        (PlaceIcon::Home, "Home", &dirs.home),
        (PlaceIcon::Desktop, "Desktop", &dirs.desktop),
        (PlaceIcon::Documents, "Documents", &dirs.documents),
        (PlaceIcon::Downloads, "Downloads", &dirs.downloads),
        (PlaceIcon::Pictures, "Pictures", &dirs.pictures),
        (PlaceIcon::Music, "Music", &dirs.music),
        (PlaceIcon::Videos, "Videos", &dirs.videos),
        (PlaceIcon::Projects, "Projects", &dirs.projects),
    ];
    let mut places: Vec<Place> = Vec::new();
    for (icon, label, path) in candidates {
        let Some(path) = path else { continue };
        if places.iter().any(|p| &p.path == path) {
            continue;
        }
        if icon != PlaceIcon::Home && dirs.home.as_ref() == Some(path) {
            continue;
        }
        places.push(Place {
            icon,
            label: label.to_owned(),
            path: path.clone(),
        });
    }
    let root = dirs
        .home
        .as_deref()
        .map_or_else(|| PathBuf::from(std::path::MAIN_SEPARATOR_STR), filesystem_root);
    Places {
        places,
        devices: vec![Place {
            icon: PlaceIcon::Filesystem,
            label: "Filesystem".to_owned(),
            path: root,
        }],
    }
}

fn filesystem_root(path: &Path) -> PathBuf {
    path.components()
        .take_while(|c| matches!(c, Component::Prefix(_) | Component::RootDir))
        .collect()
}

pub fn active_index<'a>(places: impl IntoIterator<Item = &'a Place>, cwd: &Path) -> Option<usize> {
    places
        .into_iter()
        .enumerate()
        .filter(|(_, p)| cwd.starts_with(&p.path))
        .max_by_key(|(_, p)| p.path.components().count())
        .map(|(idx, _)| idx)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dirs() -> KnownDirs {
        KnownDirs {
            home: Some(PathBuf::from("/home/me")),
            desktop: Some(PathBuf::from("/home/me")),
            documents: Some(PathBuf::from("/home/me/Documents")),
            downloads: Some(PathBuf::from("/home/me/Downloads")),
            pictures: None,
            music: None,
            videos: None,
            projects: Some(PathBuf::from("/home/me/projects")),
        }
    }

    #[test]
    fn build_keeps_existing_dirs_in_order_and_drops_aliases_of_home() {
        let places = build(&dirs());
        let labels: Vec<_> = places.places.iter().map(|p| p.label.as_str()).collect();
        assert_eq!(labels, ["Home", "Documents", "Downloads", "Projects"]);
        assert_eq!(places.devices.len(), 1);
        assert_eq!(places.devices[0].icon, PlaceIcon::Filesystem);
        if cfg!(unix) {
            assert_eq!(places.devices[0].path, PathBuf::from("/"));
        }
    }

    #[test]
    fn active_place_is_the_deepest_prefix_of_cwd() {
        let places = build(&dirs()).places;
        assert_eq!(active_index(&places, Path::new("/home/me/projects/app")), Some(3));
        assert_eq!(active_index(&places, Path::new("/home/me/notes")), Some(0));
        assert_eq!(active_index(&places, Path::new("/usr")), None);
    }

    #[test]
    fn no_home_falls_back_to_separator_root() {
        let places = build(&KnownDirs::default());
        assert!(places.places.is_empty());
        assert_eq!(
            places.devices[0].path,
            PathBuf::from(std::path::MAIN_SEPARATOR_STR)
        );
    }

    #[cfg(windows)]
    #[test]
    fn windows_root_keeps_drive_prefix() {
        assert_eq!(filesystem_root(Path::new(r"C:\Users\me")), PathBuf::from(r"C:\"));
    }
}
