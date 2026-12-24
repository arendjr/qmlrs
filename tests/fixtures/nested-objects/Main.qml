import QtQuick 2.15

QtObject {
    id: root
    property int barEvals: 0
    property int quxEvals: 0
    property int bar: readBar()
    property int qux: readQux()
    property var heldChild: null
    property int heldBarEvals: 0
    property int heldBar: readHeldBar()

    function readBar() {
        barEvals += 1;
        return backend.child.bar;
    }

    function readQux() {
        quxEvals += 1;
        return backend.child.qux;
    }

    function readHeldBar() {
        heldBarEvals += 1;
        return heldChild ? heldChild.bar : -1;
    }

    function bumpChildBar(amount) {
        backend.child.bumpBar(amount);
    }

    function setChildBar(value) {
        backend.child.bar = value;
    }

    function bumpParentChildQux(amount) {
        backend.bumpChildQux(amount);
    }

    function replaceBackendChild(bar, qux) {
        backend.replaceChild(bar, qux);
    }

    function captureChild() {
        heldChild = backend.child;
    }

    function releaseChild() {
        heldChild = null;
    }

    function bumpHeldChildBar(amount) {
        heldChild.bumpBar(amount);
    }
}
