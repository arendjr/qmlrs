use std::fmt;
use std::path::PathBuf;
use std::rc::Rc;

use crate::object::ComponentInstance;
use crate::parser::ObjectDecl;

/// A reusable QML component, produced by an inline `Component {}` or by an
/// object assigned to a `delegate`/`sourceComponent` property.
#[derive(Clone)]
pub struct Component {
    pub(crate) decl: Rc<ObjectDecl>,
    pub(crate) parent_component: Option<Rc<ComponentInstance>>,
    pub(crate) base_dir: PathBuf,
    pub(crate) name: String,
}

impl Component {
    pub(crate) fn new(
        decl: ObjectDecl,
        parent_component: Option<Rc<ComponentInstance>>,
        base_dir: PathBuf,
        name: impl Into<String>,
    ) -> Self {
        Self {
            decl: Rc::new(decl),
            parent_component,
            base_dir,
            name: name.into(),
        }
    }

    pub fn type_name(&self) -> &str {
        &self.decl.type_name
    }

    pub fn name(&self) -> &str {
        &self.name
    }
}

impl fmt::Debug for Component {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Component({})", self.decl.type_name)
    }
}
