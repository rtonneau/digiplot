//! The committed Export fixture `tests/fixtures/fig-1.json` and its import by the real
//! `literarthur digitise`.
//!
//! `fixture_is_current` checks the exporter still writes the fixture byte for byte (run with
//! `DIGIPLOT_BLESS=1` to rewrite it after an intended format change, which is also a change on the
//! LiterArthur side: see `docs/literarthur-interface.md`).
//!
//! `literarthur_imports_the_fixture` (ignored: it needs the `literarthur` binary, from
//! `$LITERARTHUR_BIN`, else `PATH`) builds a scratch base in a temp directory, imports the fixture
//! with the arguments of `digitise_args`, checks the reported record count, that a second import
//! adds nothing, and that `literarthur check --paper` reports no error for the paper (records kind
//! included: every record matches a point of the copied file).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use digiplot_core::{
    AxisScale, CalibrationPoint, CalibrationSlot, Project, RecordType, Source, XCondition,
    digitise_args, export_file_name, export_wpd,
};

const PAPER_FOLDER: &str = "2020_Doe_fixture";
const PAPER_KEY: &str = "Doe_2020";
const PAGE: u32 = 3;

fn fixture_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fig-1.json")
}

/// The fixture Project: x linear dose 0–100 Gy, y log10 G-value 0.01–10; two Datasets picked out of
/// x order (one with a tie on x), one empty Dataset.
fn fixture_project() -> Project {
    let mut p = Project::new("fixture scan");
    let cp = |px, py, value| CalibrationPoint { px, py, value };
    let c = &mut p.calibration;
    c.set_y_scale(AxisScale::Log10).unwrap();
    c.set_point(CalibrationSlot::X1, cp(100.0, 420.0, 0.0))
        .unwrap();
    c.set_point(CalibrationSlot::X2, cp(500.0, 420.0, 100.0))
        .unwrap();
    c.set_point(CalibrationSlot::Y1, cp(80.0, 400.0, 0.01))
        .unwrap();
    c.set_point(CalibrationSlot::Y2, cp(80.0, 100.0, 10.0))
        .unwrap();

    let oh = p.add_dataset("OH").unwrap();
    for (px, py) in [
        (300.0, 200.0),
        (150.5, 250.25),
        (420.3, 130.7),
        (300.0, 300.0),
        (101.2, 380.9),
    ] {
        p.add_point(oh, px, py).unwrap();
    }
    p.add_dataset("e-aq").unwrap();
    let h2o2 = p.add_dataset("H2O2").unwrap();
    p.set_dataset_colour(h2o2, [12, 34, 56]).unwrap();
    for (px, py) in [(450.75, 300.5), (200.0, 380.0), (333.3, 333.3)] {
        p.add_point(h2o2, px, py).unwrap();
    }

    let m = &mut p.metadata;
    m.paper = Some(PAPER_KEY.into());
    m.page = Some(PAGE);
    m.source = Some(Source::Main);
    m.figure = Some("Fig. 1".into());
    m.record_type = Some(RecordType::Gvalue);
    m.x_condition = Some(XCondition::Dose);
    m.x_unit = Some("Gy".into());
    m.y_unit = Some("molecules/100 eV".into());
    p
}

/// Points of the fixture Project that are exported (the empty Dataset has none).
fn point_count(p: &Project) -> usize {
    p.datasets.iter().map(|d| d.points.len()).sum()
}

#[test]
fn fixture_is_current() {
    let project = fixture_project();
    assert_eq!(export_file_name(&project), "fig-1.json");
    let text = export_wpd(&project).unwrap();
    let path = fixture_path();
    if std::env::var_os("DIGIPLOT_BLESS").is_some() {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, &text).unwrap();
    }
    let committed = fs::read_to_string(&path).expect("fixture tests/fixtures/fig-1.json");
    // Each exported Dataset carries WPD's `colorRGB` (the importer ignores it).
    assert!(text.contains("\"colorRGB\": [230, 25, 75, 255]"));
    assert!(text.contains("\"colorRGB\": [12, 34, 56, 255]"));
    // A Windows checkout may have turned the line ends into CRLF.
    assert_eq!(
        committed.replace("\r\n", "\n"),
        text,
        "the exporter no longer writes the fixture (DIGIPLOT_BLESS=1 rewrites it)"
    );
}

fn literarthur() -> PathBuf {
    std::env::var_os("LITERARTHUR_BIN")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("literarthur"))
}

fn run(root: &Path, args: &[&str]) -> Output {
    let bin = literarthur();
    let out = Command::new(&bin)
        .arg("--root")
        .arg(root)
        .args(args)
        .current_dir(root)
        .output()
        .unwrap_or_else(|e| {
            panic!(
                "cannot run `{}` (set LITERARTHUR_BIN or put literarthur on PATH): {e}",
                bin.display()
            )
        });
    println!("$ literarthur --root <tmp> {}", args.join(" "));
    print!("{}", String::from_utf8_lossy(&out.stdout));
    eprint!("{}", String::from_utf8_lossy(&out.stderr));
    out
}

/// A minimal base: `tags.toml` and one paper folder whose card, `.lite.md` (with the page marker
/// the records need) and `assets/` satisfy `literarthur check --paper`.
fn scratch_base(root: &Path) {
    fs::write(root.join("tags.toml"), "[tags]\ntest = \"A test tag\"\n").unwrap();
    let paper = root.join("papers").join(PAPER_FOLDER);
    fs::create_dir_all(paper.join("assets")).unwrap();
    fs::write(
        paper.join("card.md"),
        format!(
            "---\nkey: {PAPER_KEY}\ntitle: \"A fixture paper\"\nauthors: [Doe J.]\nyear: 2020\n\
             added: 2026-12-07\ndoi: 10.0000/fixture\ntags: [test]\ntype: article\n---\n"
        ),
    )
    .unwrap();
    fs::write(
        paper.join(format!("{PAPER_FOLDER}.lite.md")),
        format!("<!-- page {PAGE} -->\nA figure.\n"),
    )
    .unwrap();
}

#[test]
#[ignore = "needs the literarthur binary ($LITERARTHUR_BIN or PATH)"]
fn literarthur_imports_the_fixture() {
    let project = fixture_project();
    let expected = point_count(&project);
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    scratch_base(root);

    let args = digitise_args(&project, &fixture_path());
    assert_eq!(args[..3], ["literarthur", "digitise", PAPER_KEY]);
    let args: Vec<&str> = args[1..].iter().map(String::as_str).collect();

    let out = run(root, &args);
    assert!(out.status.success(), "literarthur digitise failed");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains(&format!("added {expected} record(s), skipped 0")),
        "expected {expected} records added: {stdout}"
    );

    let paper = root.join("papers").join(PAPER_FOLDER);
    let copied = fs::read(paper.join("digitised/fig-1.json")).unwrap();
    assert_eq!(copied, fs::read(fixture_path()).unwrap());
    let records = fs::read_to_string(paper.join("records.yaml")).unwrap();
    println!("records.yaml:\n{records}");
    for n in 1..=expected {
        assert!(records.contains(&format!("id: \"{PAPER_KEY}#gvalue-{n}\"")));
    }
    assert!(!records.contains(&format!("#gvalue-{}\"", expected + 1)));
    assert_eq!(
        records
            .matches("figure: {name: \"Fig. 1\", file: \"fig-1.json\"}")
            .count(),
        expected
    );
    // Every value came across as a float.
    assert!(records.contains("g: {value: 1.0, unit: \"molecules/100 eV\"}"));
    assert!(records.contains("dose: {value: 50.0, unit: \"Gy\"}"));

    // A repeated import adds nothing.
    let out = run(root, &args);
    assert!(out.status.success(), "second literarthur digitise failed");
    assert!(
        String::from_utf8_lossy(&out.stdout)
            .contains(&format!("added 0 record(s), skipped {expected}"))
    );

    let out = run(root, &["check", "--paper", PAPER_FOLDER, "--json"]);
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).expect("check --json");
    assert_eq!(
        report["errors"],
        serde_json::json!([]),
        "literarthur check --paper reports errors"
    );
    assert_eq!(report["papers"], 1);
    assert!(out.status.success());
}
