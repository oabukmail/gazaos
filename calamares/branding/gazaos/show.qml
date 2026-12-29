import QtQuick 2.15
import calamares.slideshow 1.0

Presentation {
    id: presentation

    Timer {
        interval: 8000
        running: true
        repeat: true
        onTriggered: presentation.goToNextSlide()
    }

    Slide {
        Rectangle {
            anchors.fill: parent
            color: "#09161d"

            Image {
                anchors.fill: parent
                source: "welcome.png"
                fillMode: Image.PreserveAspectCrop
                opacity: 0.32
            }

            Column {
                anchors.centerIn: parent
                spacing: 16
                width: parent.width * 0.8

                Image {
                    source: "banner.png"
                    anchors.horizontalCenter: parent.horizontalCenter
                    width: 340
                    fillMode: Image.PreserveAspectFit
                }

                Text {
                    text: "Clean, Fast, and Modern — Powered by Ubuntu 26.04 LTS"
                    color: "#f8fafc"
                    font.pixelSize: 22
                    font.bold: true
                    horizontalAlignment: Text.AlignHCenter
                    width: parent.width
                    wrapMode: Text.WordWrap
                }

                Text {
                    text: "A refined GNOME 50 Wayland desktop with Linux 7.0, adaptive light and dark themes, long-term security updates until 2031, and zero clutter."
                    color: "#cbd5e1"
                    font.pixelSize: 15
                    horizontalAlignment: Text.AlignHCenter
                    width: parent.width
                    wrapMode: Text.WordWrap
                }
            }
        }
    }

    Slide {
        Rectangle {
            anchors.fill: parent
            color: "#0b2029"

            Column {
                anchors.centerIn: parent
                spacing: 14
                width: parent.width * 0.78

                Text {
                    text: "Flatpak & Flathub Ready — No Snap Bloat"
                    color: "#34d399"
                    font.pixelSize: 24
                    font.bold: true
                    horizontalAlignment: Text.AlignHCenter
                    width: parent.width
                }

                Text {
                    text: "Install thousands of verified desktop apps directly from GNOME Software via Flathub, alongside native .deb Firefox, LibreOffice, VLC, GIMP, and Visual Studio Code."
                    color: "#e2e8f0"
                    font.pixelSize: 15
                    horizontalAlignment: Text.AlignHCenter
                    width: parent.width
                    wrapMode: Text.WordWrap
                }
            }
        }
    }

    Slide {
        Rectangle {
            anchors.fill: parent
            color: "#0f2d27"

            Column {
                anchors.centerIn: parent
                spacing: 14
                width: parent.width * 0.78

                Text {
                    text: "Built for Everyday Work & Creativity"
                    color: "#f6d365"
                    font.pixelSize: 24
                    font.bold: true
                    horizontalAlignment: Text.AlignHCenter
                    width: parent.width
                }

                Text {
                    text: "PipeWire studio-grade audio, full hardware firmware support, modern typography, and a helpful Welcome app make GazaOS ready from the very first boot."
                    color: "#e2e8f0"
                    font.pixelSize: 15
                    horizontalAlignment: Text.AlignHCenter
                    width: parent.width
                    wrapMode: Text.WordWrap
                }
            }
        }
    }
}
