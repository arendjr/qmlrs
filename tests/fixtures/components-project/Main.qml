import QtQuick 2.15

Item {
    id: root
    width: 320
    height: 120
    property int count: 2

    ShowCount {
        id: badge
        x: 10
        y: 12
        width: 220
        height: 40
        count: root.count
        label: "count"
    }
}
