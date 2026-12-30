FROM ubuntu:26.04

ENV DEBIAN_FRONTEND=noninteractive

RUN apt-get update && apt-get install -y --no-install-recommends \
    bash \
    ca-certificates \
    cargo \
    curl \
    debootstrap \
    dosfstools \
    gcc \
    gnupg \
    grub-common \
    grub-efi-amd64-bin \
    grub-pc-bin \
    grub2-common \
    libadwaita-1-dev \
    libgtk-4-dev \
    librsvg2-bin \
    mtools \
    pkg-config \
    python3 \
    python3-pil \
    python3-yaml \
    rustc \
    squashfs-tools \
    sqlite3 \
    xorriso \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /src
ENTRYPOINT ["/src/scripts/build-iso.sh"]
