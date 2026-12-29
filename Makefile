.PHONY: help validate assets build build-docker test-qemu clean

DOCKER_IMAGE ?= gazaos-builder:26.04

help:
	@echo "GazaOS 26.04 LTS (Olive) — Build Targets"
	@echo ""
	@echo "  make validate      Run static & structural validation checks"
	@echo "  make assets        Regenerate Plymouth, GRUB2, and Calamares PNG assets"
	@echo "  make build         Build bootable ISO directly on Ubuntu 26.04 host (requires sudo)"
	@echo "  make build-docker  Build bootable ISO inside a privileged Ubuntu 26.04 Docker container"
	@echo "  make test-qemu     Boot the built ISO in QEMU/KVM (UEFI if OVMF is installed)"
	@echo "  make clean         Remove work/ and dist/ build artifacts"

validate:
	./scripts/validate.sh

assets:
	python3 ./scripts/convert-assets.sh

build:
	sudo ./scripts/build-iso.sh

build-docker:
	docker build -t $(DOCKER_IMAGE) -f docker/Dockerfile .
	docker run --rm --privileged \
		-v "$(CURDIR):/src" \
		$(DOCKER_IMAGE)

test-qemu:
	./scripts/test-qemu.sh

clean:
	sudo rm -rf work dist 2>/dev/null || rm -rf work dist
