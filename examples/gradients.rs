use qmlrs::{QmlEngine, Result};

fn main() -> Result<()> {
    let mut engine = QmlEngine::new();
    engine.load_file("examples/qml/gradients.qml")?;
    engine.run()
}
