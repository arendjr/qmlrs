use qmlrs::{QmlEngine, Result};

fn main() -> Result<()> {
    let mut engine = QmlEngine::new();
    engine.load_file("examples/qml/texttransforms.qml")?;
    engine.run()
}
