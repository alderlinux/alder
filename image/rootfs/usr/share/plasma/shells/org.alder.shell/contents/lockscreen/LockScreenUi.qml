// Alder's lock screen: the wallpaper, a Fraunces clock, and one card with the avatar and the
// field. Every colour, size and duration is from Tokens.qml (design/tokens.json). Light or dark
// follows the session's colour scheme.
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

import org.kde.kirigami as Kirigami
import org.kde.plasma.private.sessions
import org.kde.plasma.private.keyboardindicator as KeyboardIndicator
import org.kde.plasma.workspace.components as PW

Item {
    id: ui

    readonly property bool isDark: Math.max(Kirigami.Theme.backgroundColor.r,
        Kirigami.Theme.backgroundColor.g, Kirigami.Theme.backgroundColor.b) < 0.5
    readonly property var c: isDark ? Tokens.dark : Tokens.light
    // The backdrop, not the card's light/dark theme, selects the backdrop scrim and clock ink
    // (#988, 19-lock-screen / lock.css).
    readonly property bool dawnBackdrop: paper.source.toString().indexOf("fen-dawn") !== -1
    readonly property color backdropScrim: dawnBackdrop ? Tokens.light.scrim : Tokens.dark.scrim
    readonly property color clockInk: dawnBackdrop
        ? Tokens.light.brand
        : (isDark ? c.ink : Tokens.light.paperRaised)
    readonly property color dateInk: dawnBackdrop
        ? Tokens.light.brand
        : (isDark ? c.ink : Tokens.light.paper)

    property bool awake: false          // the card is up (any key or pointer move)
    property bool failed: false         // the last attempt was wrong
    property string status: ""          // the line under the field
    property bool prompted: false       // PAM is waiting for the password
    property bool entered: false        // Enter was pressed and the password is not sent yet

    function wake() {
        awake = true
        idle.restart()
        authenticator.startAuthenticating()
        field.forceActiveFocus()
    }

    // startAuthenticating() does nothing until the PAM worker it starts is up, so it is asked
    // again for as long as the card is up, as upstream's lock screen does (#1426).
    Timer {
        interval: 1000
        repeat: true
        running: ui.awake && !authenticator.unlocked
        onTriggered: authenticator.startAuthenticating()
    }

    Timer {
        id: idle
        interval: 10000
        onTriggered: {
            if (field.text.length === 0) {
                ui.awake = false
                ui.failed = false
                authenticator.stopAuthenticating()
            } else {
                idle.restart()
            }
        }
    }

    Connections {
        target: authenticator
        function onFailed(kind) {
            if (kind !== 0) {
                return
            }
            ui.failed = true
            ui.status = qsTr("That password is not right")
            root.clearPassword()
            field.text = ""
            authenticator.startAuthenticating()
            shake.restart()
            idle.restart()
        }
        function onSucceeded() {
            authenticator.stopAuthenticating()
            Qt.quit()
        }
        function onPromptForSecretChanged() {
            ui.prompted = authenticator.promptForSecret !== ""
            ui.send()
        }
        // Stopping and failing drop the prompt, and a new one is announced when it arrives.
        function onStateChanged() { ui.prompted = false }
        function onInfoMessageChanged() { ui.say(authenticator.infoMessage) }
        function onErrorMessageChanged() { ui.say(authenticator.errorMessage) }
    }

    function say(msg) {
        if (msg) {
            status = msg
        }
    }

    SessionManagement { id: session }
    KeyboardIndicator.KeyState { id: caps; key: Qt.Key_CapsLock }

    MouseArea {
        anchors.fill: parent
        hoverEnabled: true
        cursorShape: ui.awake ? Qt.ArrowCursor : Qt.BlankCursor
        onPositionChanged: if (ui.awake) idle.restart(); else ui.wake()
        onPressed: ui.wake()
    }
    Keys.onPressed: event => {
        ui.wake()
        event.accepted = false
    }
    Keys.onEscapePressed: {
        ui.awake = false
        ui.failed = false
        field.text = ""
    }
    focus: true

    // The wallpaper, dimmed while the card is up. (No blur: shader effects draw nothing under the
    // software renderer the dev VM has, so a blur could not be checked; see docs/kwin-findings.md.)
    Item {
        id: backdrop
        anchors.fill: parent
        // Alder's own wallpaper, the desktop's file rasterised at build time (Qt's SVG renderer
        // ignores the filters it is made of; the locker's wallpaper plugin did not render here).
        Image {
            id: paper
            anchors.fill: parent
            source: "file:///usr/share/backgrounds/alder/fen-dawn-lock.png"
            fillMode: Image.PreserveAspectCrop
        }
        Rectangle {
            anchors.fill: parent
            color: ui.backdropScrim
            opacity: ui.awake ? 1 : 0.5
            Behavior on opacity { NumberAnimation { duration: Tokens.slow } }
        }
    }

    // The clock: the one place in the running desktop with the brand serif.
    ColumnLayout {
        id: clockBlock
        anchors.horizontalCenter: parent.horizontalCenter
        y: ui.awake ? parent.height * 0.14 : parent.height * 0.30
        spacing: Tokens.space1
        Behavior on y { NumberAnimation { duration: Tokens.slow; easing.type: Easing.OutCubic } }

        Text {
            id: time
            Layout.alignment: Qt.AlignHCenter
            font.family: Tokens.brand
            font.pixelSize: Tokens.fsHero * 2
            font.weight: Font.Normal
            font.variableAxes: ({ "opsz": 144, "SOFT": 60 })
            font.features: ({ "tnum": 1 })
            color: ui.clockInk
            text: Qt.formatTime(clock.now, "hh:mm")
            style: Text.Outline
            styleColor: "transparent"
        }
        Text {
            id: date
            Layout.alignment: Qt.AlignHCenter
            font.family: Tokens.ui
            font.pixelSize: Tokens.fsHeading
            color: ui.dateInk
            text: Qt.formatDate(clock.now, "dddd, d MMMM")
        }
    }
    QtObject {
        id: clock
        property date now: new Date()
    }
    Timer {
        interval: 1000
        running: true
        repeat: true
        onTriggered: clock.now = new Date()
    }

    // The card.
    Rectangle {
        id: card
        width: 340
        height: body.implicitHeight + Tokens.space8
        anchors.horizontalCenter: parent.horizontalCenter
        y: ui.awake ? parent.height * 0.14 + clockBlock.height + Tokens.space10 : parent.height
        opacity: ui.awake ? 1 : 0       // never invisible: the field would lose the keyboard
        radius: Tokens.radiusPanel
        color: ui.c.paperRaised
        border.color: ui.c.hairlineStrong
        border.width: 1
        Behavior on opacity { NumberAnimation { duration: Tokens.base } }
        Behavior on y { NumberAnimation { duration: Tokens.slow; easing.type: Easing.OutCubic } }

        transform: Translate { id: nudge }
        SequentialAnimation {
            id: shake
            NumberAnimation { target: nudge; property: "x"; to: -10; duration: 50 }
            NumberAnimation { target: nudge; property: "x"; to: 10; duration: 80 }
            NumberAnimation { target: nudge; property: "x"; to: -6; duration: 70 }
            NumberAnimation { target: nudge; property: "x"; to: 0; duration: 50 }
        }

        ColumnLayout {
            id: body
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.margins: Tokens.space6
            spacing: Tokens.space3

            Rectangle {
                id: avatar
                Layout.alignment: Qt.AlignHCenter
                Layout.preferredWidth: 72
                Layout.preferredHeight: 72
                radius: 36
                color: ui.c.brand
                clip: true
                Image {
                    id: photo
                    anchors.fill: parent
                    visible: status === Image.Ready
                    fillMode: Image.PreserveAspectCrop
                    source: kscreenlocker_userImage !== "" ? "file://" + kscreenlocker_userImage : ""
                    sourceSize: Qt.size(144, 144)
                }
                Text {
                    anchors.centerIn: parent
                    visible: !photo.visible
                    text: kscreenlocker_userName.charAt(0).toUpperCase()
                    font.family: Tokens.ui
                    font.pixelSize: Tokens.fsDisplay
                    color: ui.isDark ? ui.c.paper : Tokens.light.paperRaised
                }
            }
            Text {
                Layout.alignment: Qt.AlignHCenter
                text: kscreenlocker_userName
                font.family: Tokens.ui
                font.pixelSize: Tokens.fsTitle
                font.weight: Font.DemiBold
                color: ui.c.ink
            }

            // The field and the unlock button.
            RowLayout {
                spacing: Tokens.space2
                Layout.fillWidth: true
                TextField {
                    id: field
                    Layout.fillWidth: true
                    Layout.preferredHeight: 44
                    // Always focused, so the key that wakes the screen is typed, not lost.
                    focus: true
                    Keys.onPressed: event => {
                        ui.wake()
                        event.accepted = false
                    }
                    echoMode: TextInput.Password
                    placeholderText: qsTr("Password")
                    placeholderTextColor: ui.c.ink3
                    font.family: Tokens.ui
                    font.pixelSize: Tokens.fsBodyLg
                    color: ui.c.ink
                    selectionColor: ui.c.accent
                    leftPadding: Tokens.space4
                    rightPadding: Tokens.space4
                    background: Rectangle {
                        radius: Tokens.radiusControl
                        color: ui.c.fill1
                        border.width: field.activeFocus ? 2 : 1
                        border.color: ui.failed ? ui.c.dangerText
                            : (field.activeFocus ? ui.c.accent : ui.c.hairlineStrong)
                    }
                    onTextChanged: {
                        ui.entered = false      // edited after Enter: wait for Enter again
                        if (text.length > 0) {
                            ui.failed = false
                            ui.status = ""
                        }
                        idle.restart()
                    }
                    onAccepted: ui.submit()
                    Connections {
                        target: root
                        function onClearPassword() { field.text = "" }
                    }
                }
                Button {
                    id: go
                    Layout.preferredWidth: 44
                    Layout.preferredHeight: 44
                    focusPolicy: Qt.TabFocus
                    Accessible.name: qsTr("Unlock")
                    onClicked: ui.submit()
                    contentItem: Item {
                        Kirigami.Icon {
                            anchors.centerIn: parent
                            width: 18
                            height: 18
                            source: "arrow-right-symbolic"
                            color: ui.c.accentInk
                            isMask: true
                        }
                    }
                    background: Rectangle {
                        radius: Tokens.radiusControl
                        color: ui.c.accent
                        opacity: go.hovered || go.visualFocus ? 1 : 0.92
                        border.width: go.visualFocus ? 2 : 0
                        border.color: ui.c.ink
                    }
                }
            }

            // One line: a wrong password beats caps lock, which beats nothing.
            Text {
                id: line
                Layout.fillWidth: true
                Layout.minimumHeight: Tokens.fsSmall + 4
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.WordWrap
                font.family: Tokens.ui
                font.pixelSize: Tokens.fsSmall
                color: ui.failed ? ui.c.dangerText : ui.c.warnText
                text: ui.failed || ui.status !== "" ? ui.status
                    : (caps.locked ? qsTr("Caps Lock is on") : "")
            }
        }
    }

    function submit() {
        if (field.text.length === 0) {
            return
        }
        entered = true
        idle.restart()
        authenticator.startAuthenticating()
        send()
    }

    // An answer given before PAM asks is thrown away, so Enter waits for the prompt. Once per
    // Enter and once per prompt.
    function send() {
        if (!entered || !prompted) {
            return
        }
        entered = false
        prompted = false
        authenticator.respond(field.text)
    }

    // Bottom row: sleep, and the keyboard layout when there is more than one.
    RowLayout {
        id: footer
        visible: ui.awake
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.bottom: parent.bottom
        anchors.bottomMargin: Tokens.space8
        spacing: Tokens.space3

        component Chip: Button {
            id: chip
            focusPolicy: Qt.TabFocus
            implicitHeight: 36
            leftPadding: Tokens.space4
            rightPadding: Tokens.space4
            contentItem: Text {
                text: chip.text
                font.family: Tokens.ui
                font.pixelSize: Tokens.fsBody
                color: ui.c.ink
                horizontalAlignment: Text.AlignHCenter
                verticalAlignment: Text.AlignVCenter
            }
            background: Rectangle {
                radius: Tokens.radiusPill
                color: ui.c.paperRaised
                opacity: chip.hovered ? 1 : 0.94
                border.width: chip.visualFocus ? 2 : 1
                border.color: chip.visualFocus ? ui.c.accent : ui.c.hairlineStrong
            }
        }

        Chip {
            text: qsTr("Sleep")
            visible: session.canSuspend
            onClicked: session.suspend()
        }
        Chip {
            id: layoutChip
            visible: switcher.hasMultipleKeyboardLayouts
            text: switcher.layoutNames.longName
            onClicked: switcher.keyboardLayout.switchToNextLayout()
            PW.KeyboardLayoutSwitcher {
                id: switcher
                anchors.fill: parent
                acceptedButtons: Qt.NoButton
            }
        }
    }

    Component.onCompleted: {
        // A screen added while PAM is already waiting hears no new prompt.
        ui.prompted = authenticator.promptForSecret !== ""
        // Focus, but no wake(): a locker nobody has touched does not show the card.
        field.forceActiveFocus()
    }
}
