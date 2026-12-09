//! The Project file (`.digiplot.zip`) on every golden fixture: folder to zip to a
//! `MemoryStorage` session gives the same `project.json`, image bytes and golden Exports; a zip
//! made the way an external tool makes it opens too; and (with `fs`) a Project file unzips to a
//! new Project folder and a dropped one is classified.

use std::collections::BTreeMap;
use std::fs;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};

use digiplot_core::editor::session::Session;
use digiplot_core::editor::storage::{MemoryStorage, Storage};
use digiplot_core::{CsvLayout, ExportAllBytes, IoError, Project, ProjectBytes, export_all_bytes};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

type Files = BTreeMap<String, Vec<u8>>;

fn cases() -> Vec<(String, PathBuf)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/projects");
    let mut cases: Vec<(String, PathBuf)> = fs::read_dir(&root)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_dir())
        .map(|p| (p.file_name().unwrap().to_str().unwrap().to_string(), p))
        .collect();
    cases.sort();
    cases
}

/// Every file under `folder`, by `/`-separated name relative to it.
fn read_tree(folder: &Path) -> Files {
    fn walk(root: &Path, at: &Path, out: &mut Files) {
        for entry in fs::read_dir(at).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                let name = path
                    .strip_prefix(root)
                    .unwrap()
                    .components()
                    .map(|c| c.as_os_str().to_str().unwrap())
                    .collect::<Vec<_>>()
                    .join("/");
                out.insert(name, fs::read(&path).unwrap());
            }
        }
    }
    let mut out = Files::new();
    walk(folder, folder, &mut out);
    out
}

/// The golden files of a case, by the name the Export writes them under.
fn goldens(case: &Path) -> Files {
    read_tree(&case.join("golden"))
        .into_iter()
        .map(|(name, bytes)| match name.strip_suffix(".wpd.json") {
            Some(stem) => (format!("{stem}.json"), bytes),
            None => (name, bytes),
        })
        .collect()
}

/// The files of a Project folder as a [`ProjectBytes`] (what the fs-free code sees).
fn bytes_of_tree(files: &Files) -> ProjectBytes {
    let mut files = files.clone();
    let project_json = files.remove("project.json").unwrap();
    ProjectBytes {
        project_json,
        files,
    }
}

/// All the files, `project.json` included (what the Exports are made from).
fn all_files(bytes: &ProjectBytes) -> Files {
    let mut all = bytes.files.clone();
    all.insert("project.json".to_string(), bytes.project_json.clone());
    all
}

#[test]
fn every_fixture_round_trips_through_a_project_file() {
    for (name, case) in cases() {
        let tree = read_tree(&case.join("project"));
        let original = bytes_of_tree(&tree);
        let zip = original.to_zip(&name).unwrap();
        let read = ProjectBytes::from_zip(&zip).unwrap();
        assert_eq!(read, original, "{name}: the files differ after the zip");
        assert!(
            read.project_json == tree["project.json"],
            "{name}: project.json is not byte for byte the fixture's"
        );
        assert_eq!(
            read.open().unwrap(),
            Project::from_bytes(&tree["project.json"], &tree).unwrap(),
            "{name}"
        );
    }
}

#[test]
fn a_session_on_the_zip_has_the_images_and_the_golden_exports() {
    for (name, case) in cases() {
        let tree = read_tree(&case.join("project"));
        let folder_project = Project::from_bytes(&tree["project.json"], &tree).unwrap();
        let zip = bytes_of_tree(&tree).to_zip(&name).unwrap();
        let read = ProjectBytes::from_zip(&zip).unwrap();

        // The Exports of the files as read back are the golden ones.
        let files = all_files(&read);
        let ExportAllBytes {
            files: exported,
            skipped,
        } = export_all_bytes(&folder_project, &files, CsvLayout::Long);
        assert!(skipped.is_empty(), "{name}: {skipped:?}");
        assert_eq!(
            exported.into_iter().collect::<Files>(),
            goldens(&case),
            "{name}: the Exports are not the golden ones"
        );

        // A Session on MemoryStorage shows the same Project and the same image bytes.
        let storage = MemoryStorage::new(ProjectBytes {
            project_json: read.project_json.clone(),
            files: read.files.clone(),
        });
        let project = storage.open().unwrap();
        assert_eq!(project, folder_project, "{name}");
        for figure in &project.figures {
            // A format-1 image sits at the top of the folder.
            let image = tree
                .get(&figure.image_key())
                .or_else(|| tree.get(&figure.image_file))
                .unwrap_or_else(|| panic!("{name}: no image in the fixture"));
            assert!(
                storage.read_image(figure).unwrap() == *image,
                "{name}: image bytes of {}",
                figure.slug
            );
        }
        let first = &project.figures[0];
        let session = Session::new(
            project.clone(),
            storage.load_image(first).unwrap(),
            storage.image_stamp(first),
        );
        assert_eq!(session.project(), &folder_project, "{name}");
    }
}

#[test]
fn a_format_1_project_file_opens_in_a_memory_session() {
    let case = cases()
        .into_iter()
        .find(|(name, _)| name == "format-1")
        .unwrap()
        .1;
    let tree = read_tree(&case.join("project"));
    let zip = bytes_of_tree(&tree).to_zip("old").unwrap();
    let mut storage = MemoryStorage::new(ProjectBytes::from_zip(&zip).unwrap());
    let project = storage.open().unwrap();
    let figure = &project.figures[0];
    assert!(!storage.bytes().files.contains_key(&figure.image_key()));
    assert!(storage.read_image(figure).unwrap() == tree[&figure.image_file]);
    assert!(storage.image_stamp(figure).is_some());
    let session = Session::new(
        project.clone(),
        storage.load_image(figure).unwrap(),
        storage.image_stamp(figure),
    );
    assert_eq!(session.project(), &project);
    // A write migrates it: the image is in its Figure's folder, and still reads.
    storage.write_project(&project).unwrap();
    assert!(storage.bytes().files.contains_key(&figure.image_key()));
    assert!(storage.read_image(figure).unwrap() == tree[&figure.image_file]);
}

/// The zip an external tool makes from a Project folder: no wrapping folder, `/` names, a
/// folder entry for each folder (what `Compress-Archive -Path <folder>\*` produces).
fn external_zip(tree: &Files) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut folders: Vec<String> = Vec::new();
    for name in tree.keys() {
        let mut at = 0;
        while let Some(slash) = name[at..].find('/') {
            let folder = format!("{}/", &name[..at + slash]);
            if !folders.contains(&folder) {
                folders.push(folder);
            }
            at += slash + 1;
        }
    }
    for folder in &folders {
        writer.add_directory(folder, options).unwrap();
    }
    for (name, bytes) in tree {
        writer.start_file(name, options).unwrap();
        writer.write_all(bytes).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

#[test]
fn a_zip_made_by_an_external_tool_opens() {
    for (name, case) in cases() {
        let tree = read_tree(&case.join("project"));
        let zip = external_zip(&tree);
        let read = ProjectBytes::from_zip(&zip).unwrap();
        assert_eq!(read, bytes_of_tree(&tree), "{name}");
        assert_eq!(
            read.open().unwrap(),
            Project::from_bytes(&tree["project.json"], &tree).unwrap(),
            "{name}"
        );
    }
}

#[test]
fn a_zip_of_a_wrapped_folder_made_by_an_external_tool_opens() {
    let (name, case) = cases().remove(0);
    let tree = read_tree(&case.join("project"));
    let wrapped: Files = tree
        .iter()
        .map(|(n, b)| (format!("{name}.digiplot/{n}"), b.clone()))
        .collect();
    let read = ProjectBytes::from_zip(&external_zip(&wrapped)).unwrap();
    assert_eq!(read, bytes_of_tree(&tree));
}

/// What the web binding does on Save: a Session on `MemoryStorage` saves, and the storage's files
/// become the Project file. It reopens to the same Project, with the same Exports.
#[test]
fn a_project_file_saved_by_a_session_reopens_with_the_same_project_and_exports() {
    for (name, case) in cases() {
        let tree = read_tree(&case.join("project"));
        let mut storage = MemoryStorage::new(bytes_of_tree(&tree));
        let project = storage.open().unwrap();
        let first = &project.figures[0];
        let mut session = Session::new(
            project.clone(),
            storage.load_image(first).unwrap(),
            storage.image_stamp(first),
        );
        session.name_project("renamed");
        assert!(session.is_dirty());
        session.save(&mut storage).unwrap();
        assert!(!session.is_dirty(), "{name}: Save makes the Project clean");
        let zip = storage.bytes().to_zip(&session.project().name).unwrap();
        let read = ProjectBytes::from_zip(&zip).unwrap();
        let reopened = read.open().unwrap();
        assert_eq!(&reopened, session.project(), "{name}");
        assert_eq!(reopened.name, "renamed");
        let before = export_all_bytes(session.project(), &storage.bytes().files, CsvLayout::Long);
        let after = export_all_bytes(&reopened, &all_files(&read), CsvLayout::Long);
        assert_eq!(
            before, after,
            "{name}: the Exports differ after the round trip"
        );
    }
}

#[test]
fn an_invalid_project_inside_a_valid_zip_is_refused_on_open() {
    let zip = ProjectBytes {
        project_json: b"not json".to_vec(),
        files: Files::new(),
    }
    .to_zip("bad")
    .unwrap();
    let read = ProjectBytes::from_zip(&zip).unwrap();
    assert!(matches!(read.open(), Err(IoError::BadProjectFile(_))));
}

#[cfg(feature = "fs")]
mod on_disk {
    use super::*;
    use digiplot_core::{Dropped, classify_dropped};

    #[test]
    fn a_folder_is_read_and_a_project_file_unzips_to_a_new_folder() {
        for (name, case) in cases() {
            let folder = case.join("project");
            let tree = read_tree(&folder);
            let from_folder = ProjectBytes::from_folder(&folder).unwrap();
            assert_eq!(from_folder, bytes_of_tree(&tree), "{name}");

            let zip = from_folder.to_zip(&name).unwrap();
            let parent = tempfile::tempdir().unwrap();
            let read = ProjectBytes::from_zip(&zip).unwrap();
            let made = read.write_new_folder(&name, parent.path()).unwrap();
            assert_eq!(made, parent.path().join(format!("{name}.digiplot")));
            assert_eq!(
                read_tree(&made),
                tree,
                "{name}: the unzipped folder differs"
            );
            assert_eq!(
                Project::open(&made).unwrap(),
                Project::open(&folder).unwrap(),
                "{name}"
            );

            // The name is taken now: the next one is numbered.
            let second = read.write_new_folder(&name, parent.path()).unwrap();
            assert_eq!(second, parent.path().join(format!("{name}-2.digiplot")));
        }
    }

    #[test]
    fn a_folder_without_project_json_is_not_read() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("x.txt"), b"x").unwrap();
        assert!(matches!(
            ProjectBytes::from_folder(dir.path()),
            Err(IoError::MissingProjectFile(_))
        ));
    }

    #[test]
    fn a_dropped_project_file_is_classified() {
        let dir = tempfile::tempdir().unwrap();
        let zip = dir.path().join("study.digiplot.zip");
        fs::write(&zip, b"x").unwrap();
        assert_eq!(classify_dropped(&zip), Dropped::ProjectFile(zip.clone()));
        let upper = dir.path().join("STUDY.DIGIPLOT.ZIP");
        fs::write(&upper, b"x").unwrap();
        assert_eq!(
            classify_dropped(&upper),
            Dropped::ProjectFile(upper.clone())
        );
        // A plain zip, a missing file and a folder of that name are not Project files.
        let plain = dir.path().join("study.zip");
        fs::write(&plain, b"x").unwrap();
        assert_eq!(
            classify_dropped(&plain),
            Dropped::Unsupported(plain.clone())
        );
        let gone = dir.path().join("gone.digiplot.zip");
        assert_eq!(classify_dropped(&gone), Dropped::Unsupported(gone.clone()));
    }
}
