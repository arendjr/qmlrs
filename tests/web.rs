#![cfg(feature = "compiler")]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use qmlrs::project::{build_web, generate_native_host, load_project};
use qmlrs::web::{build_web_project, WebBuildOptions, WebBuildReport, WebImportMode};

fn manifest_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn example_dirs() -> Vec<PathBuf> {
    let mut directories = fs::read_dir(manifest_dir().join("examples"))
        .expect("examples directory exists")
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.join("qml-project.toml").exists())
        .collect::<Vec<_>>();
    directories.sort();
    directories
}

fn build_example(name: &str, minify: bool) -> (tempfile::TempDir, WebBuildReport) {
    let output = tempfile::tempdir().expect("tempdir");
    let project = manifest_dir().join("examples").join(name);
    let report = build_web(&project, Some(output.path().join("dist")), Some(minify))
        .unwrap_or_else(|error| panic!("example {name} builds for web: {error}"));
    (output, report)
}

fn build(
    project: &Path,
    entry: &str,
    mode: WebImportMode,
    minify: bool,
) -> (tempfile::TempDir, WebBuildReport) {
    let output = tempfile::tempdir().expect("tempdir");
    let mut options = WebBuildOptions::new(project, entry);
    options.output_dir = output.path().join("dist");
    options.import_mode = mode;
    options.minify = minify;
    let report = build_web_project(&options).expect("web bundle builds");
    (output, report)
}

fn run_harness(bundle: &Path, mode: &str) -> Option<String> {
    let harness = manifest_dir().join("tests/web/harness.mjs");
    let output = match Command::new("node")
        .arg(harness)
        .arg(bundle)
        .arg(mode)
        .output()
    {
        Ok(output) => output,
        Err(error) => {
            eprintln!("skipping web runtime test: node is unavailable ({error})");
            return None;
        }
    };
    assert!(
        output.status.success(),
        "node harness failed in mode {mode}:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn write(path: &Path, contents: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, contents).unwrap();
}

fn wasm_target_installed() -> bool {
    Command::new("rustup")
        .args(["target", "list", "--installed"])
        .output()
        .map(|output| String::from_utf8_lossy(&output.stdout).contains("wasm32-unknown-unknown"))
        .unwrap_or(false)
}

#[test]
fn project_manifest_parses_all_fields() {
    let project = tempfile::tempdir().unwrap();
    write(
        &project.path().join("qml-project.toml"),
        r#"
[project]
name = "Demo Project"
entry = "Main.qml"
title = "Demo"
backend = "backend.rs"
components = "components.rs"

[imports]
paths = ["../common", "vendor"]

[web]
output = "build/web"
minify = true
js-imports = "qt"
"#,
    );

    let manifest = load_project(project.path()).expect("manifest parses");
    assert_eq!(manifest.name, "Demo Project");
    assert_eq!(manifest.entry, PathBuf::from("Main.qml"));
    assert_eq!(manifest.title.as_deref(), Some("Demo"));
    assert_eq!(manifest.output, PathBuf::from("build/web"));
    assert!(manifest.minify);
    assert_eq!(manifest.import_mode, WebImportMode::QtStyle);
    assert_eq!(manifest.backend, Some(PathBuf::from("backend.rs")));
    assert_eq!(manifest.components, Some(PathBuf::from("components.rs")));
    assert_eq!(
        manifest.import_paths,
        vec![PathBuf::from("../common"), PathBuf::from("vendor")]
    );
}

#[test]
fn project_manifest_rejects_absolute_entry() {
    let project = tempfile::tempdir().unwrap();
    write(
        &project.path().join("qml-project.toml"),
        "[project]\nname = \"bad\"\nentry = \"/tmp/Main.qml\"\n",
    );
    let error = load_project(project.path()).expect_err("absolute entry is rejected");
    assert!(error.to_string().contains("must be relative"));
}

#[test]
fn ownership_example_runs_on_the_web_target() {
    let (_output, report) = build_example("ownership", false);
    let Some(output) = run_harness(&report.output_dir, "ownership") else {
        return;
    };
    assert!(
        output.contains("\"animation\":40"),
        "ownership example result was {output}"
    );
}

#[test]
fn every_example_builds_and_boots_for_web() {
    let mut built = 0;
    for directory in example_dirs() {
        let name = directory
            .file_name()
            .and_then(|name| name.to_str())
            .expect("example has a name");
        // The todo example needs a wasm bundle; it is covered separately so
        // machines without the wasm target can still run the other examples.
        if name == "todo" {
            continue;
        }
        // Any example with a Rust backend (such as the editor) requires the
        // wasm target for its web build.
        let manifest = load_project(&directory).expect("example manifest parses");
        if manifest.backend.is_some() && !wasm_target_installed() {
            eprintln!("skipping {name} web build: wasm32-unknown-unknown is unavailable");
            continue;
        }
        let (_output, report) = build_example(name, false);
        assert!(report.component_count >= 1, "{name} produced no components");
        for file in ["index.html", "styles.css", "qmlrs-runtime.js", "project.js"] {
            assert!(
                report.output_dir.join(file).exists(),
                "{name} bundle is missing {file}"
            );
        }
        if name == "gallery" {
            assert!(
                report.output_dir.join("assets/qmlrs-logo.png").exists(),
                "gallery image asset was not copied"
            );
        }
        if run_harness(&report.output_dir, "smoke").is_none() {
            return;
        }
        built += 1;
    }
    assert!(
        built >= 9,
        "expected at least nine web examples, got {built}"
    );
}

#[test]
fn web_sibling_anchors_use_the_referenced_edges() {
    let project = tempfile::tempdir().unwrap();
    write(
        &project.path().join("Main.qml"),
        r##"
        import QtQuick 2.15
        Item {
            width: 300
            height: 200
            Rectangle { id: first; x: 10; y: 20; width: 100; height: 50 }
            Rectangle {
                id: second
                anchors.left: first.right
                anchors.top: first.bottom
                width: 30
                height: 30
            }
            Rectangle {
                id: third
                anchors.left: second.right
                anchors.top: second.bottom
                width: 20
                height: 20
            }
        }
        "##,
    );
    let (_output, report) = build(project.path(), "Main.qml", WebImportMode::Esm, false);
    let Some(output) = run_harness(&report.output_dir, "anchors") else {
        return;
    };
    assert!(
        output.contains("\"x\":110") && output.contains("\"y\":70"),
        "web sibling anchors were wrong: {output}"
    );
    assert!(
        output.contains("\"x3\":140") && output.contains("\"y3\":100"),
        "chained web anchors were wrong: {output}"
    );
}

#[test]
fn counter_web_bundle_updates_dependent_text_bindings() {
    let (_output, report) = build_example("counter", false);
    let Some(output) = run_harness(&report.output_dir, "counter") else {
        return;
    };
    assert!(
        output.contains("\"count\":0"),
        "counter result was {output}"
    );
}

#[test]
fn js_import_bundle_copies_ecmascript_modules() {
    let (_output, report) = build_example("jsimport", false);
    for file in ["modules/js/toolbox.js", "modules/js/curve.js"] {
        assert!(
            report.output_dir.join(file).exists(),
            "jsimport bundle is missing {file}"
        );
    }
    let project_js = fs::read_to_string(report.output_dir.join("project.js")).unwrap();
    assert!(
        project_js.contains("Toolbox"),
        "generated project lost the JS import alias"
    );
    assert!(
        project_js.contains("__qmljs_0"),
        "generated project has no JS module binding"
    );
    let _ = run_harness(&report.output_dir, "smoke");
}

#[test]
fn web_build_does_not_copy_previous_bundles_as_modules() {
    let project = tempfile::tempdir().unwrap();
    write(
        &project.path().join("Main.qml"),
        "import QtQuick 2.15\nItem { Text { text: \"ok\" } }\n",
    );
    write(
        &project.path().join("dist/qmlrs-runtime.js"),
        "export const stale = true;\n",
    );
    write(
        &project.path().join("dist/project.js"),
        "export const stale = true;\n",
    );

    let (_output, report) = build(project.path(), "Main.qml", WebImportMode::Esm, false);
    assert!(
        !report.output_dir.join("modules/dist").exists(),
        "previous web bundle was copied into the new bundle"
    );
    assert!(
        !report
            .output_dir
            .join("modules/dist/qmlrs-runtime.js")
            .exists(),
        "stale runtime was copied into the new bundle"
    );
}

#[test]
fn todo_web_bundle_runs_the_shared_rust_backend() {
    if !wasm_target_installed() {
        eprintln!("skipping WASM todo test: wasm32-unknown-unknown target is unavailable");
        return;
    }
    let (_output, report) = build_example("todo", false);
    assert!(report.wasm.is_some(), "wasm artifact was not reported");
    for file in ["app.wasm", "qmlrs-wasm.js"] {
        assert!(
            report.output_dir.join(file).exists(),
            "todo bundle is missing {file}"
        );
    }
    let project_js = fs::read_to_string(report.output_dir.join("project.js")).unwrap();
    assert!(
        project_js.contains("backend.todos"),
        "generated project does not reference the Rust model"
    );
    assert!(
        project_js.contains("loadWasm"),
        "generated project does not load the wasm bridge"
    );

    let Some(output) = run_harness(&report.output_dir, "todo") else {
        return;
    };
    assert!(
        output.contains("\"rows\":4"),
        "todo backend result was {output}"
    );
}

#[test]
fn editor_application_builds_for_web_and_boots() {
    if !wasm_target_installed() {
        eprintln!("skipping WASM editor test: wasm32-unknown-unknown target is unavailable");
        return;
    }
    let project = manifest_dir().join("apps/editor");
    let output = tempfile::tempdir().expect("tempdir");
    let report = build_web(&project, Some(output.path().join("dist")), Some(false))
        .expect("editor application builds for web");
    assert!(
        report.wasm.is_some(),
        "editor wasm artifact was not reported"
    );
    for file in [
        "index.html",
        "styles.css",
        "qmlrs-runtime.js",
        "project.js",
        "app.wasm",
        "qmlrs-wasm.js",
    ] {
        assert!(
            report.output_dir.join(file).exists(),
            "editor bundle is missing {file}"
        );
    }
    let project_js = fs::read_to_string(report.output_dir.join("project.js")).unwrap();
    assert!(
        project_js.contains("\"selectionBounds\", \"var\", \"[]\""),
        "array property defaults must survive web compilation"
    );
    let Some(output) = run_harness(&report.output_dir, "smoke") else {
        return;
    };
    assert!(
        output.contains("ok"),
        "editor bundle did not boot: {output}"
    );
    let Some(output) = run_harness(&report.output_dir, "editor-highlight") else {
        return;
    };
    assert!(
        output.contains("ok"),
        "editor syntax overlay failed in the browser runtime: {output}"
    );
    let Some(output) = run_harness(&report.output_dir, "editor-panels") else {
        return;
    };
    assert!(
        output.contains("\"width\":") && output.contains("\"contentY\":"),
        "editor panels did not scroll and resize in the browser runtime: {output}"
    );
}

#[test]
fn custom_rust_components_run_in_the_web_runtime() {
    if !wasm_target_installed() {
        eprintln!("skipping WASM custom component test: target is unavailable");
        return;
    }
    let project = manifest_dir().join("tests/fixtures/components-project");
    let output = tempfile::tempdir().expect("tempdir");
    let report = build_web(&project, Some(output.path().join("dist")), Some(false))
        .expect("custom component project builds for web");
    assert!(
        report.wasm.is_some(),
        "a project with components.rs must produce a wasm bundle"
    );
    let Some(output) = run_harness(&report.output_dir, "custom") else {
        return;
    };
    assert!(
        output.contains("ok"),
        "custom component bundle failed: {output}"
    );
}

#[test]
fn web_minification_shrinks_and_still_runs() {
    let (_plain_output, plain) = build_example("counter", false);
    let (_mini_output, minified) = build_example("counter", true);

    let size = |report: &WebBuildReport| {
        ["qmlrs-runtime.js", "project.js", "styles.css"]
            .iter()
            .map(|name| fs::metadata(report.output_dir.join(name)).unwrap().len())
            .sum::<u64>()
    };
    assert!(
        size(&minified) < size(&plain),
        "minified bundle was not smaller ({} vs {})",
        size(&minified),
        size(&plain)
    );
    let runtime = fs::read_to_string(minified.output_dir.join("qmlrs-runtime.js")).unwrap();
    assert!(
        !runtime.contains("qmlrs web runtime"),
        "minified runtime retained its header comment"
    );
    let Some(output) = run_harness(&minified.output_dir, "smoke") else {
        return;
    };
    assert!(output.contains("ok"), "minified bundle did not boot");
}

#[test]
fn esm_and_qt_style_imports_are_selectable() {
    let project = tempfile::tempdir().unwrap();
    write(
        &project.path().join("esm.js"),
        "export function double(value) { return value * 2; }\nexport const offset = 1;\n",
    );
    write(
        &project.path().join("qt.js"),
        "function double(value) { return value * 2; }\nvar offset = 1;\n",
    );
    let qml = |file: &str| {
        format!(
            "import QtQuick 2.15\nimport \"{file}\"\nItem {{\n  id: root\n  property int value: double(21) + offset\n  Text {{ text: root.value }}\n}}\n"
        )
    };
    write(&project.path().join("EsmMain.qml"), &qml("esm.js"));
    write(&project.path().join("QtMain.qml"), &qml("qt.js"));

    let (_esm_output, esm) = build(project.path(), "EsmMain.qml", WebImportMode::Esm, false);
    let Some(output) = run_harness(&esm.output_dir, "esm") else {
        return;
    };
    assert!(output.contains("\"value\":43"), "ESM value was {output}");

    let (_qt_output, qt) = build(project.path(), "QtMain.qml", WebImportMode::QtStyle, false);
    assert!(
        qt.output_dir.join("modules/qt.js.qt.mjs").exists(),
        "Qt-style wrapper was not generated"
    );
    let wrapper = fs::read_to_string(qt.output_dir.join("modules/qt.js.qt.mjs")).unwrap();
    assert!(
        wrapper.contains("export {"),
        "Qt-style wrapper has no exports"
    );
    let project_js = fs::read_to_string(qt.output_dir.join("project.js")).unwrap();
    assert!(
        project_js.contains("qt.js.qt.mjs"),
        "generated project does not import the Qt-style wrapper"
    );
    let Some(output) = run_harness(&qt.output_dir, "qt") else {
        return;
    };
    assert!(
        output.contains("\"value\":43"),
        "Qt-style value was {output}"
    );
}

#[test]
fn states_example_runs_when_extend_and_change_scripts_on_web() {
    let (_output, report) = build_example("states", false);
    let Some(output) = run_harness(&report.output_dir, "states") else {
        return;
    };
    assert!(
        output.contains("\"runs\":12"),
        "states example result was {output}"
    );
}

#[test]
fn web_state_when_extend_and_change_scripts_run() {
    let project = tempfile::tempdir().unwrap();
    write(
        &project.path().join("Main.qml"),
        r#"
        import QtQuick 2.15

        Item {
            id: root
            width: 300
            height: 200
            property bool flag: false
            property int runs: 0
            property string log: ""

            Rectangle {
                id: box
                width: 10
                height: 10
                color: "red"
            }

            states: [
                State {
                    name: "first"
                    when: root.flag
                    PropertyChanges { target: box; width: 100 }
                },
                State {
                    name: "second"
                    when: root.flag
                    PropertyChanges { target: box; width: 200 }
                },
                State {
                    name: "base"
                    PropertyChanges { target: box; width: 100; color: "green" }
                },
                State {
                    name: "child"
                    extend: "base"
                    PropertyChanges { target: box; height: 50; color: "blue" }
                },
                State {
                    name: "one"
                    StateChangeScript {
                        script: {
                            root.runs += 1
                        }
                    }
                },
                State {
                    name: "two"
                    extend: "one"
                    StateChangeScript { source: "root.log = 'two'; root.runs += 10" }
                }
            ]
        }
        "#,
    );
    let (_output, report) = build(project.path(), "Main.qml", WebImportMode::Esm, false);
    let Some(output) = run_harness(&report.output_dir, "stateops") else {
        return;
    };
    assert!(
        output.contains("\"runs\":12"),
        "state operation result was {output}"
    );
}

#[test]
fn web_models_states_and_behavior_run() {
    let project = tempfile::tempdir().unwrap();
    write(
        &project.path().join("Main.qml"),
        r#"
        import QtQuick 2.15

        Item {
            id: root
            width: 300
            height: 400
            property int total: model.count
            property string first: model.get(0).title

            function add(title) {
                model.append({ title: title, done: false });
            }

            ListModel {
                id: model
                ListElement { title: "One"; done: false }
                ListElement { title: "Two"; done: true }
            }

            Column {
                id: column
                Repeater {
                    model: model
                    delegate: Text {
                        text: title + (done ? "!" : "?")
                    }
                }
            }

            ListView {
                id: list
                y: 200
                width: 300
                height: 100
                model: ["a", "b", "c"]
                delegate: Text {
                    width: list.width
                    text: modelData
                }
            }

            Rectangle {
                id: box
                width: 50
                height: 20
                states: [
                    State {
                        name: "wide"
                        PropertyChanges { target: box; width: 200 }
                    }
                ]
                transitions: [
                    Transition {
                        from: "*"; to: "wide"
                        NumberAnimation { property: "width"; duration: 100 }
                    }
                ]
                Behavior on width {
                    NumberAnimation { duration: 100 }
                }
            }
        }
        "#,
    );
    let (_output, report) = build(project.path(), "Main.qml", WebImportMode::Esm, false);
    let Some(output) = run_harness(&report.output_dir, "models") else {
        return;
    };
    assert!(output.contains("\"total\":3"), "model result was {output}");
}

#[test]
fn generated_native_host_enables_native_dialogs_only_when_needed() {
    let editor = generate_native_host(&manifest_dir().join("apps/editor"))
        .expect("editor native host generates");
    let cargo = fs::read_to_string(editor.join("Cargo.toml")).unwrap();
    assert!(
        cargo.contains("native-dialogs"),
        "editor host must enable the XDG file dialog support"
    );
    assert!(
        cargo.contains("[profile.dev]") && cargo.contains("opt-level = 2"),
        "native hosts must use the optimized development profile"
    );

    let counter = generate_native_host(&manifest_dir().join("examples/counter"))
        .expect("counter native host generates");
    let cargo = fs::read_to_string(counter.join("Cargo.toml")).unwrap();
    assert!(
        !cargo.contains("native-dialogs"),
        "projects without FileDialog should not link the portal client"
    );
}

#[test]
fn generated_native_host_installs_application_components() {
    let generated = generate_native_host(&manifest_dir().join("tests/fixtures/components-project"))
        .expect("components native host generates");
    let main = fs::read_to_string(generated.join("src/main.rs")).unwrap();
    assert!(
        main.contains("mod components;"),
        "components module missing"
    );
    assert!(
        main.contains("components::install(&mut engine);"),
        "components install call missing"
    );
}

#[test]
fn generated_native_host_wires_backend_import_paths_and_entry() {
    let generated = generate_native_host(&manifest_dir().join("examples/todo"))
        .expect("todo native host generates");
    let main = fs::read_to_string(generated.join("src/main.rs")).unwrap();
    assert!(main.contains("mod backend;"), "backend module missing");
    assert!(
        main.contains("backend::install(&mut engine);"),
        "backend install call missing"
    );
    assert!(main.contains("Main.qml"), "entry path missing");
    let cargo = fs::read_to_string(generated.join("Cargo.toml")).unwrap();
    assert!(
        cargo.contains("[workspace]"),
        "generated crate joins a workspace"
    );
    assert!(
        cargo.contains("qmlrs"),
        "generated crate has no qmlrs dependency"
    );
    assert!(
        cargo.contains("default-features = false"),
        "generated host should not link the web compiler"
    );
    assert!(
        cargo.contains("lto = \"fat\""),
        "generated host has no size-oriented release profile"
    );

    let generated = generate_native_host(&manifest_dir().join("examples/animations"))
        .expect("animations native host generates");
    let main = fs::read_to_string(generated.join("src/main.rs")).unwrap();
    assert!(
        main.contains("engine.add_import_path("),
        "import paths are not forwarded to the native engine"
    );
    assert!(main.contains("common"), "common import path missing");
}

#[test]
fn web_flickable_scrolls_and_clamps_content() {
    let project = tempfile::tempdir().unwrap();
    write(
        &project.path().join("Main.qml"),
        r##"import QtQuick 2.15
Rectangle {
    width: 120
    height: 80

    Flickable {
        id: flick
        width: 100
        height: 60

        Column {
            width: 100
            Rectangle { id: first; width: 100; height: 30; color: "#336699" }
            Rectangle { width: 100; height: 30; color: "#336699" }
            Rectangle { width: 100; height: 30; color: "#336699" }
            Rectangle { width: 100; height: 30; color: "#336699" }
            Rectangle { width: 100; height: 30; color: "#336699" }
            Rectangle { width: 100; height: 30; color: "#336699" }
        }
    }
}
"##,
    );
    let (_output, report) = build(project.path(), "Main.qml", WebImportMode::Esm, false);
    let Some(output) = run_harness(&report.output_dir, "flickable") else {
        return;
    };
    assert!(
        output.contains("\"contentY\":120") && output.contains("\"max\":120"),
        "web flickable did not scroll and clamp: {output}"
    );
}
