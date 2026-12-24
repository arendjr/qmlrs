#![cfg(feature = "compiler")]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use qmlrs::project::{
    build_web, generate_native_host, generate_native_precompiled_host, load_project,
};
use qmlrs::web::{build_web_project, WebBuildOptions, WebBuildReport, WebImportMode};
use qmlrs::{JsImportMode, QmlEngine, QmlObject, Value};

#[path = "fixtures/components-project/components.rs"]
mod fixture_components;

#[path = "../examples/todo/backend.rs"]
mod todo_backend;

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

fn write_js_bundle_fixture(project: &Path) {
    write(
        &project.join("qml-project.toml"),
        "[project]\nname = \"js-bundle-fixture\"\nentry = \"Main.qml\"\n",
    );
    write(
        &project.join("Main.qml"),
        r##"import QtQuick 2.15
import "helpers.js" as Helpers
import "counter.js" as Counter

Item {
    id: root
    property int direct: Helpers.exportedScale(3)
    property int twice: Helpers.scaledTwice(3)
    property int nsValue: Helpers.namespaceValue()
    property int extra: Helpers.extras()
    property int namespaceDefault: Helpers.StarNamespace.default + Helpers.StarNamespace.starA
    property int shorthand: Helpers.objectLiteral().importedValue + Helpers.objectLiteral().factor
    property int counterInitial: Counter.value
    function bump() { return Helpers.helperBump(); }
    function readCounter() { return Counter.value; }
    function readLive() { return Helpers.liveValue; }
    function readImported() { return Helpers.readImported(); }
    function readExportedImported() { return Helpers.exportedImported; }
}
"##,
    );
    write(
        &project.join("lib/scale.js"),
        r#"export default function scale(value) {
    return value * 4;
}
export const factor = 3;
"#,
    );
    write(
        &project.join("counter.js"),
        r#"export let value = 0;
export function bump() {
    value += 1;
    return value;
}
"#,
    );
    write(
        &project.join("anon.js"),
        "export default function () { return 7; }\n",
    );
    write(&project.join("expr.js"), "export default { answer: 9 };\n");
    write(
        &project.join("klass.js"),
        "export default class { static value() { return 4; } }\n",
    );
    write(
        &project.join("side.js"),
        "export let initialized = false;\ninitialized = true;\n",
    );
    write(
        &project.join("star.js"),
        "export const starA = 5;\nexport const starB = 6;\nexport default 99;\n",
    );
    write(
        &project.join("star-reexport.js"),
        "export * from \"./star.js\";\n",
    );
    write(
        &project.join("helpers.js"),
        r#"import scale, { factor } from "./lib/scale.js";
import * as ScaleNS from "./lib/scale.js";
import { bump as bumpCounter, value as importedValue } from "./counter.js";
import anon from "./anon.js";
import expr from "./expr.js";
import Klass from "./klass.js";
import "./side.js";
import { initialized as sideInitialized } from "./side.js";
import * as StarAll from "./star-reexport.js";

export { default as exportedScale } from "./lib/scale.js";
export { value as liveValue, bump } from "./counter.js";
export * as StarNamespace from "./star.js";
export { importedValue as exportedImported };

export function scaledTwice(value) {
    return scale(scale(value));
}

export function helperBump() {
    return bumpCounter();
}

export function namespaceValue() {
    return factor + ScaleNS.default(2);
}

export function readImported() {
    return importedValue;
}

export function extras() {
    return anon() + expr.answer + Klass.value() + (sideInitialized ? 1 : 0) + StarAll.starA + StarAll.starB;
}

export function objectLiteral() {
    return { importedValue, factor };
}
"#,
    );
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
icon = "assets/icon.png"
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
    assert_eq!(manifest.icon, Some(PathBuf::from("assets/icon.png")));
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
fn controls_embed_and_run_in_the_web_bundle() {
    let project = tempfile::tempdir().unwrap();
    write(
        &project.path().join("Main.qml"),
        r##"import QtQuick 2.15
import QtQuick.Controls 2.15
Rectangle {
    id: page
    width: 380
    height: 760
    color: "#202326"
    property int clicks: 0
    property bool checked: false
    property string accepted: ""
    property string choice: ""
    property bool flag: false
    property int toolClicks: 0
    property int roundClicks: 0
    property int tabIndex: 0
    property string menuAction: ""
    property string dialogAccepted: ""
    Column {
        x: 20
        y: 20
        spacing: 8
        Label { id: title; text: "Hello Controls" }
        Button { id: button; text: "Run"; onClicked: page.clicks += 1 }
        CheckBox { id: check; text: "Enable"; onToggled: page.checked = checked }
        TextField {
            id: field
            width: 180
            placeholderText: "Name"
            onAccepted: page.accepted = text
        }
        Row {
            spacing: 8
            RadioButton {
                id: radioA
                text: "One"
                checked: true
                onToggled: if (checked) page.choice = "one"
            }
            RadioButton {
                id: radioB
                text: "Two"
                onToggled: if (checked) page.choice = "two"
            }
        }
        Switch {
            id: flagSwitch
            text: "Flag"
            onToggled: page.flag = checked
        }
        Slider {
            id: slider
            width: 180
            from: 0
            to: 100
            stepSize: 10
            value: 40
        }
        ProgressBar {
            id: progress
            width: 180
            from: 0
            to: 100
            value: slider.value
        }
        Row {
            spacing: 8
            ToolButton {
                id: tool
                text: "Tool"
                onClicked: page.toolClicks += 1
            }
            RoundButton {
                id: round
                text: "+"
                checkable: true
                onClicked: page.roundClicks += 1
            }
        }
        TextArea {
            id: area
            width: 180
            height: 60
            placeholderText: "Notes"
        }
        ScrollBar {
            id: scroll
            width: 8
            height: 80
            size: 0.5
            position: 0.25
            active: true
        }
        TabBar {
            id: tabs
            width: 180
            height: 36
            onCurrentIndexChanged: page.tabIndex = currentIndex
            TabButton { id: tab1; text: "First" }
            TabButton { id: tab2; text: "Second" }
        }
        Menu {
            id: menu
            width: 180
            visible: true
            MenuItem {
                id: menuItem
                text: "Run Action"
                onTriggered: page.menuAction = "ran"
            }
        }
        Dialog {
            id: dialog
            width: 200
            height: 140
            title: "Web Dialog"
            onAccepted: page.dialogAccepted = "accepted"
        }
    }
}
"##,
    );
    let _project_output = tempfile::tempdir().unwrap();
    let (_output, report) = build(project.path(), "Main.qml", WebImportMode::Esm, false);
    let project_js = fs::read_to_string(report.output_dir.join("project.js")).unwrap();
    for embedded in [
        "Label",
        "TextField",
        "RadioButton",
        "Slider",
        "TextArea",
        "ScrollBar",
        "TabBar",
        "MenuItem",
        "Dialog",
    ] {
        assert!(
            project_js.contains(embedded),
            "embedded Controls component {embedded} missing from the web bundle"
        );
    }
    let Some(output) = run_harness(&report.output_dir, "controls") else {
        return;
    };
    assert!(output.contains("ok"), "web Controls failed: {output}");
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
fn js_import_bundle_combines_ecmascript_modules() {
    let (_output, report) = build_example("jsimport", false);
    assert!(
        !report.output_dir.join("modules").exists(),
        "web bundle should inline JavaScript modules instead of copying them"
    );
    let project_js = fs::read_to_string(report.output_dir.join("project.js")).unwrap();
    assert!(
        project_js.contains("Toolbox"),
        "generated project lost the JS import alias"
    );
    assert!(
        project_js.contains("__qmlrs_js_") && project_js.contains("Object.defineProperty"),
        "generated project has no bundled JS module namespaces"
    );
    assert!(
        !project_js.contains("import * as __qmljs_"),
        "generated project still imports separate JS module files"
    );
    assert!(
        project_js.contains("accent") && project_js.contains("palette"),
        "bundled module sources are missing from project.js"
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
fn nested_object_web_bundle_invalidates_leaf_properties() {
    if !wasm_target_installed() {
        eprintln!("skipping WASM nested test: wasm32-unknown-unknown target is unavailable");
        return;
    }
    let project = manifest_dir().join("tests/fixtures/nested-objects");
    let output = tempfile::tempdir().expect("tempdir");
    let report = build_web(&project, Some(output.path().join("dist")), Some(false))
        .expect("nested objects fixture builds for web");
    assert!(report.wasm.is_some(), "wasm artifact was not reported");
    let Some(output) = run_harness(&report.output_dir, "nested") else {
        return;
    };
    assert!(
        output.contains("\"barEvals\":5") && output.contains("\"quxEvals\":5"),
        "nested object backend result was {output}"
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
        !qt.output_dir.join("modules").exists(),
        "Qt-style imports should also be bundled into project.js"
    );
    let project_js = fs::read_to_string(qt.output_dir.join("project.js")).unwrap();
    assert!(
        project_js.contains("function double") && project_js.contains("\"offset\""),
        "Qt-style module source/getters are missing from the bundled module"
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

fn find_qml_by_id(node: &QmlObject, id: &str) -> Option<QmlObject> {
    if node.id().as_deref() == Some(id) {
        return Some(node.clone());
    }
    for child in node.children() {
        if let Some(found) = find_qml_by_id(&child, id) {
            return Some(found);
        }
    }
    None
}

#[test]
fn native_precompiled_embeds_controls() {
    let project = tempfile::tempdir().unwrap();
    write(
        &project.path().join("qml-project.toml"),
        "[project]\nname = \"precompiled-controls\"\nentry = \"Main.qml\"\n",
    );
    write(
        &project.path().join("Main.qml"),
        r##"import QtQuick 2.15
import QtQuick.Controls 2.15

Item {
    width: 240
    height: 120
    property int clicks: 0
    Button {
        id: button
        x: 20
        y: 20
        text: "Precompiled Button"
        onClicked: clicks += 1
    }
}
"##,
    );
    let generated = generate_native_precompiled_host(project.path())
        .expect("precompiled host with Controls generates");
    let blob = fs::read(generated.join("precompiled.qmlrs")).unwrap();
    let text = String::from_utf8_lossy(&blob);
    assert!(
        text.contains("Button.qml"),
        "precompiled blob is missing the embedded Button component"
    );

    fs::remove_file(project.path().join("Main.qml")).unwrap();
    let mut engine = QmlEngine::new();
    let root = engine
        .load_precompiled(&blob)
        .expect("precompiled Controls project loads without source files");
    let button = find_qml_by_id(&root, "button").expect("precompiled button exists");
    assert_eq!(
        engine.get_property(&button, "text"),
        Value::String("Precompiled Button".into())
    );
    let scene = engine.scene();
    assert!(
        scene.items.iter().any(|item| {
            if let qmlrs::SceneItem::Text { text, .. } = item {
                text.text == "Precompiled Button"
            } else {
                false
            }
        }),
        "precompiled button label was not rendered"
    );
}

#[test]
fn native_precompiled_loads_custom_components_and_rust_backends() {
    let generated =
        generate_native_precompiled_host(&manifest_dir().join("tests/fixtures/components-project"))
            .expect("components precompiled host generates");
    let blob = fs::read(generated.join("precompiled.qmlrs")).unwrap();
    let mut engine = QmlEngine::new();
    fixture_components::install(&mut engine);
    let root = engine
        .load_precompiled(&blob)
        .expect("precompiled custom component project loads");
    let badge = find_qml_by_id(&root, "badge").expect("custom component instance exists");
    assert_eq!(engine.get_property(&badge, "count"), Value::Number(2.0));

    let generated = generate_native_precompiled_host(&manifest_dir().join("examples/todo"))
        .expect("todo precompiled host generates");
    let blob = fs::read(generated.join("precompiled.qmlrs")).unwrap();
    let mut engine = QmlEngine::new();
    todo_backend::install(&mut engine);
    let root = engine
        .load_precompiled(&blob)
        .expect("precompiled todo project loads");
    let list = find_qml_by_id(&root, "list").expect("todo ListView exists");
    assert_eq!(engine.get_property(&list, "count"), Value::Number(3.0));
}

#[test]
fn web_bundles_esm_modules_into_a_single_javascript_module() {
    let project = tempfile::tempdir().unwrap();
    write_js_bundle_fixture(project.path());
    for minify in [false, true] {
        let (_output, report) = build(project.path(), "Main.qml", WebImportMode::Esm, minify);
        assert!(
            !report.output_dir.join("modules").exists(),
            "bundled project should not emit a modules directory"
        );
        let project_js = fs::read_to_string(report.output_dir.join("project.js")).unwrap();
        assert!(
            !project_js.contains("./modules/"),
            "project.js still contains separate module imports"
        );
        let Some(output) = run_harness(&report.output_dir, "jsbundle") else {
            return;
        };
        assert!(
            output.contains("\"value\":48") && output.contains("\"counter\":1"),
            "bundled ESM semantics failed: {output}"
        );
    }
}

#[test]
fn generated_native_precompiled_host_matches_native_feature_selection() {
    let editor = generate_native_precompiled_host(&manifest_dir().join("apps/editor"))
        .expect("editor precompiled native host generates");
    let cargo = fs::read_to_string(editor.join("Cargo.toml")).unwrap();
    assert!(
        cargo.contains("native-dialogs"),
        "precompiled editor host must enable the XDG file dialog support"
    );
    assert!(
        cargo.contains("qml-parser") && cargo.contains("file-dialog") && cargo.contains("images"),
        "precompiled editor host needs live-preview parsing, embedded dialogs and image loading"
    );
    assert!(
        cargo.contains("[profile.dev]") && cargo.contains("opt-level = 2"),
        "precompiled native hosts must use the optimized development profile"
    );
    let main = fs::read_to_string(editor.join("src/main.rs")).unwrap();
    assert!(main.contains("include_bytes!(\"../precompiled.qmlrs\")"));
    assert!(main.contains("engine.load_precompiled(PRECOMPILED)?;"));
    assert!(
        !main.contains("load_file"),
        "precompiled host still loads QML files"
    );
    assert!(!main.contains("add_import_path"));
    assert!(
        fs::metadata(editor.join("precompiled.qmlrs"))
            .unwrap()
            .len()
            > 0
    );

    let counter = generate_native_precompiled_host(&manifest_dir().join("examples/counter"))
        .expect("counter precompiled native host generates");
    let cargo = fs::read_to_string(counter.join("Cargo.toml")).unwrap();
    assert!(
        !cargo.contains("native-dialogs"),
        "projects without FileDialog should not link the portal client"
    );
    for feature in ["qml-parser", "file-dialog", "native-dialogs", "images"] {
        assert!(
            !cargo.contains(feature),
            "plain precompiled counter host should not enable {feature}:\n{cargo}"
        );
    }
    assert!(
        fs::metadata(counter.join("precompiled.qmlrs"))
            .unwrap()
            .len()
            > 0
    );

    let gallery = generate_native_precompiled_host(&manifest_dir().join("examples/gallery"))
        .expect("gallery precompiled native host generates");
    let cargo = fs::read_to_string(gallery.join("Cargo.toml")).unwrap();
    assert!(
        cargo.contains("images"),
        "projects using Image must retain image decoding"
    );
    assert!(
        !cargo.contains("qml-parser") && !cargo.contains("file-dialog"),
        "gallery does not need runtime QML parsing or embedded dialogs"
    );

    let todo = generate_native_precompiled_host(&manifest_dir().join("examples/todo"))
        .expect("todo precompiled native host generates");
    let cargo = fs::read_to_string(todo.join("Cargo.toml")).unwrap();
    assert!(
        cargo.contains("qml-parser")
            && cargo.contains("file-dialog")
            && cargo.contains("images")
            && !cargo.contains("native-dialogs"),
        "projects with a Rust backend keep source parsing and dialogs but not the portal client"
    );
}

#[test]
fn generated_native_precompiled_host_wires_components_backend_and_imports() {
    let generated =
        generate_native_precompiled_host(&manifest_dir().join("tests/fixtures/components-project"))
            .expect("components precompiled host generates");
    let main = fs::read_to_string(generated.join("src/main.rs")).unwrap();
    assert!(main.contains("mod components;"));
    assert!(main.contains("components::install(&mut engine);"));
    assert!(main.contains("engine.load_precompiled(PRECOMPILED)?;"));
    let cargo = fs::read_to_string(generated.join("Cargo.toml")).unwrap();
    assert!(
        cargo.contains("images") && !cargo.contains("qml-parser") && !cargo.contains("file-dialog"),
        "custom Rust components keep images but do not force the QML parser or dialogs"
    );

    let generated = generate_native_precompiled_host(&manifest_dir().join("examples/todo"))
        .expect("todo precompiled host generates");
    let main = fs::read_to_string(generated.join("src/main.rs")).unwrap();
    assert!(main.contains("mod backend;"));
    assert!(main.contains("backend::install(&mut engine);"));
    let blob = fs::read(generated.join("precompiled.qmlrs")).unwrap();
    assert!(
        String::from_utf8_lossy(&blob).contains("Main.qml"),
        "precompiled data does not reference the entry component"
    );

    let generated = generate_native_precompiled_host(&manifest_dir().join("examples/animations"))
        .expect("animations precompiled host generates");
    let main = fs::read_to_string(generated.join("src/main.rs")).unwrap();
    assert!(main.contains("engine.set_js_import_mode(JsImportMode::Esm);"));
    assert!(
        !main.contains("add_import_path"),
        "precompiled host should resolve components from embedded metadata"
    );
    let blob = fs::read(generated.join("precompiled.qmlrs")).unwrap();
    assert!(
        String::from_utf8_lossy(&blob).contains("FpsCounter.qml"),
        "import-path component was not precompiled"
    );

    let generated = generate_native_precompiled_host(&manifest_dir().join("examples/jsimport"))
        .expect("jsimport precompiled host generates");
    let blob = fs::read(generated.join("precompiled.qmlrs")).unwrap();
    let blob = String::from_utf8_lossy(&blob);
    assert!(blob.contains("toolbox.js") && blob.contains("curve.js"));
}

#[test]
fn native_precompiled_runtime_runs_without_source_files() {
    let project = tempfile::tempdir().unwrap();
    write(
        &project.path().join("qml-project.toml"),
        "[project]\nname = \"precompiled-runtime\"\nentry = \"Main.qml\"\n",
    );
    write(
        &project.path().join("Main.qml"),
        r##"import QtQuick 2.15
import "js/toolbox.js" as Toolbox

Rectangle {
    id: root
    width: 200
    height: 100

    property string computed: Toolbox.describe(2) + " / " + card.labelText

    function setCard(value) {
        card.labelText = value;
    }

    Reachable {
        id: card
        x: 10
        y: 12
        width: 90
        height: 30
    }
}
"##,
    );
    write(
        &project.path().join("Reachable.qml"),
        r##"import QtQuick 2.15

Rectangle {
    id: self
    property string labelText: "liveMarker"
    color: "#336699"
}
"##,
    );
    write(
        &project.path().join("Dead.qml"),
        "this is intentionally invalid dead QML deadMarker {\n",
    );
    write(
        &project.path().join("js/toolbox.js"),
        r#"import { suffix } from "./curve.js";
export function describe(count) {
    return count + suffix;
}
"#,
    );
    write(
        &project.path().join("js/curve.js"),
        "export const suffix = \" interactions\";\n",
    );

    let generated = generate_native_precompiled_host(project.path())
        .expect("precompiled host generates with dead component present");
    let blob = fs::read(generated.join("precompiled.qmlrs")).unwrap();
    let text = String::from_utf8_lossy(&blob);
    assert!(
        text.contains("liveMarker"),
        "reachable component missing from blob"
    );
    assert!(
        text.contains("interactions"),
        "imported JS module missing from blob"
    );
    assert!(
        !text.contains("import { suffix } from"),
        "precompiled JS modules are still stored as separate source files"
    );
    assert!(
        text.contains("toolbox.js") && text.contains("curve.js"),
        "precompiled JS module metadata is missing"
    );
    assert!(
        !text.contains("deadMarker"),
        "unreachable QML component was included in the precompiled data"
    );

    // The compiled runtime must not touch the original QML or JS files.
    fs::remove_file(project.path().join("Main.qml")).unwrap();
    fs::remove_file(project.path().join("Reachable.qml")).unwrap();
    fs::remove_file(project.path().join("Dead.qml")).unwrap();
    fs::remove_dir_all(project.path().join("js")).unwrap();

    let mut engine = QmlEngine::new();
    let root = engine
        .load_precompiled(&blob)
        .expect("precompiled project loads without source files");
    assert_eq!(
        engine.get_property(&root, "computed"),
        Value::String("2 interactions / liveMarker".into())
    );
    engine
        .invoke(&root, "setCard", &[Value::String("updated".into())])
        .unwrap();
    assert_eq!(
        engine.get_property(&root, "computed"),
        Value::String("2 interactions / updated".into())
    );
    let card = find_qml_by_id(&root, "card").expect("precompiled component exists");
    assert_eq!(card.type_name(), "Rectangle");
    assert_eq!(
        engine.get_property(&card, "labelText"),
        Value::String("updated".into())
    );
}

#[test]
fn native_precompiled_bundles_esm_modules_into_a_single_module() {
    let project = tempfile::tempdir().unwrap();
    write_js_bundle_fixture(project.path());
    let generated = generate_native_precompiled_host(project.path())
        .expect("precompiled host with bundled JS modules generates");
    let blob = fs::read(generated.join("precompiled.qmlrs")).unwrap();
    let text = String::from_utf8_lossy(&blob);
    assert!(
        text.contains("helpers.js") && text.contains("counter.js") && text.contains("lib/scale.js"),
        "precompiled JS module metadata is missing"
    );
    assert!(
        !text.contains("from \"./lib/scale.js\"") && !text.contains("from \"./counter.js\""),
        "precompiled JavaScript modules were not combined into a single module"
    );

    fs::remove_file(project.path().join("Main.qml")).unwrap();
    for name in [
        "helpers.js",
        "counter.js",
        "anon.js",
        "expr.js",
        "klass.js",
        "side.js",
        "star.js",
        "star-reexport.js",
    ] {
        fs::remove_file(project.path().join(name)).unwrap();
    }
    fs::remove_dir_all(project.path().join("lib")).unwrap();

    let mut engine = QmlEngine::new();
    let root = engine
        .load_precompiled(&blob)
        .expect("precompiled bundled project loads without source files");
    assert_eq!(engine.get_property(&root, "direct"), Value::Number(12.0));
    assert_eq!(engine.get_property(&root, "twice"), Value::Number(48.0));
    assert_eq!(engine.get_property(&root, "nsValue"), Value::Number(11.0));
    assert_eq!(engine.get_property(&root, "extra"), Value::Number(32.0));
    assert_eq!(
        engine.get_property(&root, "namespaceDefault"),
        Value::Number(104.0)
    );
    assert_eq!(engine.get_property(&root, "shorthand"), Value::Number(3.0));
    assert_eq!(
        engine.get_property(&root, "counterInitial"),
        Value::Number(0.0)
    );
    assert_eq!(
        engine.invoke(&root, "readCounter", &[]).unwrap(),
        Value::Number(0.0)
    );
    assert_eq!(
        engine.invoke(&root, "readLive", &[]).unwrap(),
        Value::Number(0.0)
    );
    assert_eq!(
        engine.invoke(&root, "readImported", &[]).unwrap(),
        Value::Number(0.0)
    );
    assert_eq!(
        engine.invoke(&root, "readExportedImported", &[]).unwrap(),
        Value::Number(0.0)
    );
    assert_eq!(
        engine.invoke(&root, "bump", &[]).unwrap(),
        Value::Number(1.0)
    );
    assert_eq!(
        engine.invoke(&root, "readCounter", &[]).unwrap(),
        Value::Number(1.0)
    );
    assert_eq!(
        engine.invoke(&root, "readLive", &[]).unwrap(),
        Value::Number(1.0)
    );
    assert_eq!(
        engine.invoke(&root, "readImported", &[]).unwrap(),
        Value::Number(1.0),
        "import bindings should stay live in the combined precompiled module"
    );
    assert_eq!(
        engine.invoke(&root, "readExportedImported", &[]).unwrap(),
        Value::Number(1.0),
        "exported import bindings should stay live in the combined precompiled module"
    );
}

#[test]
fn native_precompiled_embeds_filedialog_and_qt_style_scripts() {
    let project = tempfile::tempdir().unwrap();
    write(
        &project.path().join("qml-project.toml"),
        "[project]\nname = \"precompiled-dialog\"\nentry = \"Main.qml\"\n\n[web]\njs-imports = \"qt\"\n",
    );
    write(
        &project.path().join("Main.qml"),
        r##"import QtQuick 2.15
import "helpers.js" as Helpers

Rectangle {
    id: root
    width: 120
    height: 80
    property string value: Helpers.greet()
    property int start: Helpers.counter
    function bumpHelper() { return Helpers.bump(); }
    function readHelper() { return Helpers.current(); }
    FileDialog {
        id: dialog
        title: "Precompiled Dialog"
    }
}
"##,
    );
    write(
        &project.path().join("helpers.js"),
        "var counter = 0;\nfunction greet() { return \"qt-style\"; }\nfunction bump() { counter += 1; return counter; }\nfunction current() { return counter; }\n",
    );

    let generated = generate_native_precompiled_host(project.path())
        .expect("precompiled host with FileDialog generates");
    let main = fs::read_to_string(generated.join("src/main.rs")).unwrap();
    assert!(main.contains("JsImportMode::QtStyle"));
    let blob = fs::read(generated.join("precompiled.qmlrs")).unwrap();
    let text = String::from_utf8_lossy(&blob);
    assert!(text.contains("FileDialog.qml"));
    assert!(text.contains("helpers.js"));

    fs::remove_file(project.path().join("Main.qml")).unwrap();
    fs::remove_file(project.path().join("helpers.js")).unwrap();

    let mut engine = QmlEngine::new();
    engine.set_js_import_mode(JsImportMode::QtStyle);
    let root = engine
        .load_precompiled(&blob)
        .expect("precompiled project with FileDialog loads");
    assert_eq!(
        engine.get_property(&root, "value"),
        Value::String("qt-style".into())
    );
    assert_eq!(engine.get_property(&root, "start"), Value::Number(0.0));
    assert_eq!(
        engine.invoke(&root, "bumpHelper", &[]).unwrap(),
        Value::Number(1.0)
    );
    assert_eq!(
        engine.invoke(&root, "bumpHelper", &[]).unwrap(),
        Value::Number(2.0)
    );
    assert_eq!(
        engine.invoke(&root, "readHelper", &[]).unwrap(),
        Value::Number(2.0),
        "Qt-style bundled variables should expose live bindings"
    );
    let dialog = find_qml_by_id(&root, "dialog").expect("embedded FileDialog exists");
    assert_eq!(
        engine.get_property(&dialog, "title"),
        Value::String("Precompiled Dialog".into())
    );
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
fn webview_builds_for_web_and_enables_native_servo_only_when_used() {
    let project = tempfile::tempdir().unwrap();
    write(
        &project.path().join("qml-project.toml"),
        "[project]\nname = \"webview-fixture\"\nentry = \"Main.qml\"\n",
    );
    write(
        &project.path().join("Main.qml"),
        r##"import QtQuick 2.15
import QtWebView 1.15
Item {
    id: root
    width: 400
    height: 300
    property int lastStatus: -1
    property string lastUrl: ""
    property string lastTitle: ""
    property var jsResult: 0
    property bool initialized: false
    Component.onCompleted: root.initialized = true
    function runJs() {
        web.runJavaScript("21 * 2", function(result) { root.jsResult = result; });
    }

    WebView {
        id: web
        x: 10
        y: 20
        width: 320
        height: 200
        url: "https://example.test/page"
        onLoadingChanged: {
            root.lastStatus = loadRequest.status;
            root.lastUrl = loadRequest.url;
        }
        onTitleChanged: root.lastTitle = title
    }
}
"##,
    );
    let (_output, report) = build(project.path(), "Main.qml", WebImportMode::Esm, false);
    let Some(output) = run_harness(&report.output_dir, "webview") else {
        return;
    };
    assert!(
        output.contains("\"title\":\"Example Title\""),
        "web WebView harness result was {output}"
    );

    let generated = generate_native_host(project.path()).expect("WebView native host generates");
    let cargo = fs::read_to_string(generated.join("Cargo.toml")).unwrap();
    assert!(
        cargo.contains("\"webview\""),
        "native host for a WebView project must enable the webview feature"
    );

    let generated = generate_native_precompiled_host(project.path())
        .expect("WebView precompiled native host generates");
    let cargo = fs::read_to_string(generated.join("Cargo.toml")).unwrap();
    assert!(
        cargo.contains("\"webview\""),
        "precompiled native host for a WebView project must enable the webview feature"
    );

    let counter = generate_native_host(&manifest_dir().join("examples/counter"))
        .expect("counter native host generates");
    let cargo = fs::read_to_string(counter.join("Cargo.toml")).unwrap();
    assert!(
        !cargo.contains("\"webview\""),
        "projects without WebView must not link Servo"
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
fn window_icons_flow_through_manifest_qml_and_native_hosts() {
    let project = tempfile::tempdir().unwrap();
    write(
        &project.path().join("qml-project.toml"),
        "[project]\nname = \"icon-fixture\"\nentry = \"Main.qml\"\nicon = \"assets/manifest.png\"\n",
    );
    write(
        &project.path().join("Main.qml"),
        "import QtQuick 2.15\nimport QtQuick.Window 2.15\nWindow { icon: \"assets/window.png\" }\n",
    );
    write(&project.path().join("assets/manifest.png"), "manifest-icon");
    write(&project.path().join("assets/window.png"), "window-icon");

    let manifest = load_project(project.path()).expect("manifest parses");
    assert_eq!(manifest.icon, Some(PathBuf::from("assets/manifest.png")));

    let output = tempfile::tempdir().unwrap();
    let report = build_web(
        project.path(),
        Some(output.path().join("dist")),
        Some(false),
    )
    .expect("web bundle builds");
    assert!(report.output_dir.join("assets/manifest.png").exists());
    assert!(report.output_dir.join("assets/window.png").exists());
    let html = fs::read_to_string(report.output_dir.join("index.html")).unwrap();
    assert!(
        html.contains("<link rel=\"icon\" href=\"assets/window.png\">"),
        "QML Window.icon should override the manifest favicon: {html}"
    );
    let project_js = fs::read_to_string(report.output_dir.join("project.js")).unwrap();
    assert!(
        project_js.contains(r#""icon", {e: "\"assets/window.png\""}"#),
        "compiled Window.icon should point at the copied asset: {project_js}"
    );
    if let Some(output) = run_harness(&report.output_dir, "favicon") {
        assert!(
            output.contains("\"href\":\"assets/window.png\""),
            "web runtime should apply Window.icon as the favicon: {output}"
        );
    }

    let generated = generate_native_host(project.path()).expect("native host generates");
    let main = fs::read_to_string(generated.join("src/main.rs")).unwrap();
    assert!(
        main.contains("app_id: Some(\"icon-fixture\".to_string())"),
        "native host should set the application ID: {main}"
    );
    assert!(
        main.contains("icon: Some(std::path::PathBuf::from(")
            && main.contains("assets/manifest.png"),
        "native host should pass the manifest icon: {main}"
    );

    let generated = generate_native_precompiled_host(project.path())
        .expect("precompiled native host generates");
    let main = fs::read_to_string(generated.join("src/main.rs")).unwrap();
    assert!(
        main.contains("icon: Some(std::path::PathBuf::from(")
            && main.contains("assets/manifest.png"),
        "precompiled native host should pass the manifest icon: {main}"
    );
}

#[test]
fn manifest_icon_must_be_relative() {
    let project = tempfile::tempdir().unwrap();
    write(
        &project.path().join("qml-project.toml"),
        "[project]\nname = \"icon-fixture\"\nentry = \"Main.qml\"\nicon = \"/tmp/icon.png\"\n",
    );
    let error = load_project(project.path()).expect_err("absolute icon is rejected");
    assert!(error.to_string().contains("must be relative"));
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
