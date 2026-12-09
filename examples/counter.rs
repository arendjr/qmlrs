use qmlrs::{QmlEngine, Result};

fn main() -> Result<()> {
    let mut engine = QmlEngine::new();
    engine.load_file("examples/qml/counter.qml")?;
    engine.run()
}
