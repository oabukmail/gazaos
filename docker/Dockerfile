FROM ubuntu:26.04

ENV DEBIAN_FRONTEND=noninteractive

RUN apt-get update && apt-get install -y --no-install-recommends \
    bash \
    ca-certificates \
    curl \
    debootstrap \
    dosfstools \
    gnupg \
    grub-common \
    grub-efi-amd64-bin \
    grub-pc-bin \
    grub2-common \
    librsvg2-bin \
    mtools \
    python3 \
    python3-pil \
    python3-yaml \
    squashfs-tools \
    xorriso \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /src
ENTRYPOINT ["/src/scripts/build-iso.sh"]
