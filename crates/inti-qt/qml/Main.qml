import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

import io.inti.Installer

ApplicationWindow {
    id: window
    width: 460
    height: 360
    minimumWidth: 460
    minimumHeight: 360
    maximumWidth: 460
    maximumHeight: 360
    title: qsTr("Inti Installer")
    visible: true

    Controller {
        id: controller
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 18
        spacing: 12

        Label {
            text: qsTr("Inti Installer")
            font.pointSize: 16
            font.bold: true
        }

        Label {
            id: infoLabel
            text: controller.info_text
            wrapMode: Text.Wrap
            Layout.fillWidth: true
        }

        ProgressBar {
            id: progressBar
            visible: controller.busy
            from: 0
            to: 100
            value: controller.progress
            Layout.fillWidth: true
        }

        Label {
            id: statusLabel
            text: controller.status
            wrapMode: Text.Wrap
            visible: controller.status !== ""
            Layout.fillWidth: true
        }

        ScrollView {
            id: logScroll
            visible: controller.log !== ""
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true

            TextArea {
                text: controller.log
                readOnly: true
                wrapMode: Text.Wrap
            }
        }

        RowLayout {
            spacing: 8

            Button {
                text: controller.action_label
                visible: !controller.busy && !controller.is_appimage && !controller.is_flatpak && controller.info_text !== "" && !controller.done
                onClicked: controller.install()
            }

            Button {
                text: controller.action_label + " (usuario)"
                visible: !controller.busy && controller.is_flatpak && controller.info_text !== "" && !controller.done
                onClicked: controller.install_user()
            }

            Button {
                text: controller.action_label + " (sistema)"
                visible: !controller.busy && controller.is_flatpak && controller.info_text !== "" && !controller.done
                onClicked: controller.install_system()
            }

            Button {
                text: qsTr("Ejecutar")
                visible: !controller.busy && controller.is_appimage
                onClicked: controller.run_appimage()
            }

            Button {
                text: qsTr("Integrar al menú")
                visible: !controller.busy && controller.is_appimage
                onClicked: controller.integrate()
            }

            Button {
                text: qsTr("Instalar dependencias")
                visible: controller.can_fix
                onClicked: controller.fix_deps()
            }

            Button {
                text: qsTr("Cerrar")
                visible: controller.done
                onClicked: Qt.quit()
            }
        }
    }

    Component.onCompleted: {
        // Recibe el archivo pasado por línea de comandos (el primer argumento
        // después del ejecutable). Qt Quick expone argv en Qt.application.arguments.
        var args = Qt.application.arguments
        if (args.length > 1) {
            controller.open(args[1])
        }
    }

    Connections {
        target: controller
        function onFinished(success, message) {
            statusLabel.text = message
        }
    }
}
