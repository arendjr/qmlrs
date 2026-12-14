use qmlrs::{ComponentHost, CustomComponent, CustomNode, Result};

pub fn install<H: ComponentHost>(host: &mut H) {
    host.register_component(
        CustomComponent::new("ShowCount")
            .property("count", 0)
            .property("label", "value")
            .build(build_badge),
    );
}

fn build_badge(context: &qmlrs::CustomComponentContext<'_>) -> Result<CustomNode> {
    let count = context.number("count") as i64;
    let label = context.string("label");
    Ok(CustomNode::new("Rectangle")
        .property("width", context.width())
        .property("height", context.height())
        .property("radius", 6)
        .property("color", "#1f6feb")
        .child(
            CustomNode::new("Text")
                .property("x", 8)
                .property("y", 8)
                .property("color", "#ffffff")
                .property("text", format!("{label}={count}")),
        ))
}
