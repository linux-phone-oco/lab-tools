# The checks every change to lab-tools passes, declared once (backlog lab-tools-checks-declared-once, decision
# 2026-12-09-checks-declared-once). Land's local route runs `make land-check` on the merged tree in a fresh
# worktree; each CI job runs `make land-check` (ci.yml), with the part it runs named by LAND_CHECK_PART, so the job names stay as they are.
#
# land-check is the "build, test, lint" job and the changelog rule. The five parts after them need what a hosted
# runner gives or take what a landing should not wait for (sudo, an apparmor sysctl, apt, Docker with qemu-user, an
# Alpine or an Arch container): each is its own target, run by its own CI job as `make land-check` with LAND_CHECK_PART set to its
# name, and they are not in land-check on the lab machine.
#
# Tools the checks fetch or build are kept under the cache, one folder per set of pins, never in ~/.local/bin.
# A binary cargo builds is under $${CARGO_TARGET_DIR:-target}: land sets CARGO_TARGET_DIR.

RELEASE_PLZ := 0.4.3
E2FSPROGS := 1.47.2
E2FSPROGS_SHA256 := 08242e64ca0e8194d9c1caad49762b19209a06318199b63ce74ae4ef2d74e63c
E2FSPROGS_URLS := https://cdn.kernel.org/pub/linux/kernel/people/tytso/e2fsprogs/v$(E2FSPROGS)/e2fsprogs-$(E2FSPROGS).tar.xz https://mirrors.edge.kernel.org/pub/linux/kernel/people/tytso/e2fsprogs/v$(E2FSPROGS)/e2fsprogs-$(E2FSPROGS).tar.xz
NFPM := 2.49.0
NFPM_SHA256 := 2afaa5ffb5e3493402e31e7c67a5a1fb42133e3f66fc315ca0051934125561c7

TOOLS := $(or $(XDG_CACHE_HOME),$(HOME)/.cache)/lab-tools/tools/release-plz-$(RELEASE_PLZ)-e2fsprogs-$(E2FSPROGS)-nfpm-$(NFPM)
TARGET := $(or $(CARGO_TARGET_DIR),target)
export PATH := $(TOOLS)/bin:$(PATH)
DEVLAB_CROSS := $(HOME)/.local/share/devlab-cross
ON_RUNNER :=$(filter true,$(GITHUB_ACTIONS))

.NOTPARALLEL:

# The workspace's tests. CI runs the whole, as cargo runs it. Elsewhere (land, a session) land-check runs the
# tests the change can break - the changed crates, every crate that depends on them (cargo's graph and
# .github/land-check/rules.toml, which declares what the graph does not know), the virtual-machine tests
# always, and the whole whenever it cannot tell - with the test binaries side by side; its last line names what
# ran and why. main's CI is the whole, whatever ran here. LAND_CHECK_WHOLE=1 runs the whole here too. It takes
# what the phones' runs leave: the lowest priority, two test binaries side by side.
LAND_CHECK_CRATE := --manifest-path .github/land-check/Cargo.toml --target-dir $(TARGET)
ifeq ($(ON_RUNNER),true)
# the runner has no virtual machine (no kernel or static busybox for one): the tests that boot one are ignored there
# and say so; everywhere else they run
WORKSPACE_TESTS := RUSTFLAGS='--cfg lpoco_no_vm' cargo test --workspace --locked
else
WORKSPACE_TESTS := cargo build --locked $(LAND_CHECK_CRATE) && nice -n 19 ionice -c 3 $(TARGET)/debug/land-check test
endif

.PHONY: land-check land-check-build land-check-changelog land-check-osfact-scripts land-check-osfact-deb \
	land-check-osfact-deb-arm64 land-check-health-openrc land-check-lab-host-arch runner-userns cross-aarch64 \
	build-ffs-acm-aarch64

# LAND_CHECK_PART names the parts to run (default: build and changelog); a CI job for a part that needs a hosted
# runner sets it, so every pull-request job runs the one command, make land-check.
land-check: $(addprefix land-check-,$(or $(LAND_CHECK_PART),build changelog))

# CI job "build, test, lint".
land-check-build: $(TOOLS)/bin/rust-script $(TOOLS)/bin/release-plz cross-aarch64
	cargo fmt --all -- --check
	cargo fmt --manifest-path .github/land-check/Cargo.toml -- --check
	cargo clippy --workspace --all-targets --locked -- -D warnings
	cargo clippy $(LAND_CHECK_CRATE) --all-targets --locked -- -D warnings
	@# the programs as they ship, as `cargo install` builds them: without the dev-dependencies' features, which
	@# every other build here has on, so a program that leans on one compiles here and not on a lab host
	@# (proof: lpoco/tests/ci_cross.rs)
	cargo check --workspace --locked
	@# every lab apk names its licence, url, origin and a public source (AGPL-3.0 6(d))
	.github/check-apk-origin.sh
	.github/test-check-apk-origin.sh
	@# the helpers that run on a phone build for its architecture: lpoco-ffs-acm, static (the aarch64 GCC links it,
	@# as on the lab, health/build.sh); proof: lpoco/tests/ci_cross.rs
	$(MAKE) --no-print-directory build-ffs-acm-aarch64
	@# bringup's rust-script example test runs the script; the release test runs release-plz on a fixture workspace.
	@# What rust-script builds for the tests is this target folder's own cache, $(TARGET)/tmp/cache/rust-script
	@# (never ~/.cache/rust-script, shared and not pruned): each run starts it empty, so it holds one run's
	@# builds and ends with the target folder (backlog rust-script-cache-owned; attended/tests/rust_script_cache.rs)
	rm -rf $(TARGET)/tmp/cache/rust-script
	@# what decides what is not run is proven before it decides (.github/land-check/tests)
	cargo test $(LAND_CHECK_CRATE) --locked
	$(WORKSPACE_TESTS)

# A changelog never changes without a version (.github/check-changelog.sh; proof: lpoco/tests/changelog_check.rs):
# the change is the last commit, whether it is a branch squashed onto main (land's tree) or a pull request's merge.
land-check-changelog:
	sh .github/check-changelog.sh HEAD^ HEAD

# The standard library for aarch64 musl. On a runner rustup adds it and apt gives the linker. On the lab machine it
# comes from the toolchain kept beside the system's, ~/.local/share/devlab-cross (as health/build.sh); a host with
# neither is told so by name.
ifeq ($(ON_RUNNER),true)
cross-aarch64:
	rustup target add aarch64-unknown-linux-musl
	sudo apt-get -o Acquire::Retries=3 -o Acquire::http::Timeout=30 update -qq
	sudo apt-get -o Acquire::Retries=3 -o Acquire::http::Timeout=30 install -y -qq gcc-aarch64-linux-gnu
else
cross-aarch64:
	@command -v aarch64-linux-gnu-gcc >/dev/null || { echo "cross-aarch64: aarch64-linux-gnu-gcc is not installed" >&2; exit 1; }
	@test -d "$$(rustc --print target-libdir --target aarch64-unknown-linux-musl 2>/dev/null)" || test -d $(DEVLAB_CROSS)/rustup || { echo "cross-aarch64: no standard library for aarch64-unknown-linux-musl (rustup target add, or $(DEVLAB_CROSS))" >&2; exit 1; }
endif

# CI job "osfact builds a foreign root (scripts in a user namespace)". Measured 2026-11-30 (runs 46480338350,
# 46481360444, 46483303205): the runner needs the namespace opened (runner-userns) and an mke2fs whose -d takes a tar
# (e2fsprogs below). Proof: osfact/tests/root_scripts.rs, the ignored real build.
land-check-osfact-scripts: runner-userns $(TOOLS)/bin/mke2fs
	uname -r
	-sysctl kernel.apparmor_restrict_unprivileged_userns kernel.unprivileged_userns_clone user.max_user_namespaces
	id
	grep "^$$(id -un):" /etc/subuid /etc/subgid || echo "no subordinate ids for $$(id -un)"
	unshare --version
	command -v newuidmap debugfs sha256sum openssl
	cargo test -p osfact --test root_scripts -- --ignored --nocapture
	@# a pack's pinned versions and its kept package files: the same root from them, while no repository answers too
	@# (osfact/tests/pack_pins_versions.rs, osfact/tests/pack_kept_packages.rs)
	cargo test -p osfact --test pack_pins_versions -- --ignored --nocapture
	cargo test -p osfact --test pack_kept_packages -- --ignored --nocapture

# CI job "osfact builds a Debian root (mmdebstrap in a user namespace)". Nothing is installed for it, on the runner or
# on the lab host: osfact brings the small Debian mmdebstrap runs in (the distribution file's [tools]) and takes the
# root's packages from snapshot.debian.org at its [snapshot] date. Proof: osfact/tests/rootfs_deb.rs,
# osfact/tests/index_holds.rs.
land-check-osfact-deb: runner-userns $(TOOLS)/bin/mke2fs
	command -v newuidmap && command -v ar && command -v xz && command -v curl && command -v debugfs
	cargo test -p osfact --test rootfs_deb -- --ignored --nocapture || { \
	  for d in /tmp/osfact-rootfs-deb-real-*/work; do \
	    unshare --map-auto --map-root-user --mount -- diff -rq "$$d/tree-1" "$$d/tree-2" | head -60; \
	  done; exit 1; }
	@# the package half of osfact-check-sees-a-distribution-gap, on the archive itself: neard is in no trixie index
	cargo test -p osfact --test index_holds -- --ignored --nocapture

# CI job "our .deb packed and installed for arm64 (qemu-user)": lpoco-health, console-scale and neard as .deb for
# arm64; the binaries are cross-built static, neard is built in an arm64 trixie container and every .deb is installed
# in one, both under qemu-user (CI's docker/setup-qemu-action registers it). Proof: osfact/tests/packaged_deb.rs.
# A device layer's .debs (kernel, boot image, config) are installed the same way: layer/tests/packages_in_containers.rs.
land-check-osfact-deb-arm64: cross-aarch64 $(TOOLS)/bin/nfpm
	cargo test -p osfact --test packaged_deb -- --ignored --nocapture each_deb_installs_in_an_arm64_trixie_under_qemu
	cargo test -p lpoco-layer --test packages_in_containers -- --ignored --nocapture the_devices_debs_install_in_an_arm64_trixie_under_qemu

# CI job "lpoco-health's after-boot service on OpenRC (Alpine container)": the script as the package installs it and
# lpoco-health built static for the runner's machine (musl, as the phone's is). Proof: health/tests/openrc_after_boot_state.rs.
land-check-health-openrc:
ifeq ($(ON_RUNNER),true)
	rustup target add x86_64-unknown-linux-musl
endif
	cargo build --locked -p lpoco-health --target x86_64-unknown-linux-musl
	LPOCO_HEALTH_STATIC="$(abspath $(TARGET))/x86_64-unknown-linux-musl/debug/lpoco-health" cargo test --locked -p lpoco-health --test openrc_after_boot_state -- --ignored --nocapture

# CI job "the lab host's two packages in a throwaway Arch": a booted archlinux container, the public package built
# from its PKGBUILD and served as [grenudi] stands, the values package and each root line as `lpoco host` prints
# them, then taken back. Docker and the network; nothing as root on the machine (the container is privileged on a
# GitHub-hosted runner only). Proof: host/tests/lab_host_in_arch.rs.
land-check-lab-host-arch:
	timeout -k 30s 30m cargo test --locked -p lpoco-host --test lab_host_in_arch -- --ignored --nocapture

# The runner's apparmor restriction on unprivileged user namespaces (measured on run 46480338350, kernel
# 7.0.0-1020-azure: the sysctl is 1 and unshare is refused). Elsewhere the host's own setting stands.
runner-userns:
ifeq ($(ON_RUNNER),true)
	sudo sysctl -w kernel.apparmor_restrict_unprivileged_userns=0
endif
	unshare --map-auto --map-root-user --mount id

# lpoco-ffs-acm for the phone's architecture, static; the aarch64 GCC links it. With the target's standard library
# in the system's toolchain (a runner after rustup target add) cargo builds it; on the lab machine the library comes
# from the rustup beside the system's (as health/build.sh).
build-ffs-acm-aarch64:
	@export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER=aarch64-linux-gnu-gcc; \
	set -e; \
	v=$$(rustc -V | cut -d" " -f2); \
	if [ -d "$$(rustc --print target-libdir --target aarch64-unknown-linux-musl 2>/dev/null)" ]; then \
	  cargo build --release --locked -p lpoco-ffs-acm --target aarch64-unknown-linux-musl; \
	else \
	  RUSTUP_HOME=$(DEVLAB_CROSS)/rustup CARGO_HOME=$(DEVLAB_CROSS)/cargo \
	    nix-shell -p rustup --run "rustup target add --toolchain $$v aarch64-unknown-linux-musl; cargo +$$v build --release --locked -p lpoco-ffs-acm --target aarch64-unknown-linux-musl"; \
	fi

# rust-script and release-plz at the pin: the host's own when it is at the version, else built under the cache.
$(TOOLS)/bin/rust-script:
	mkdir -p $(TOOLS)/bin
	if command -v rust-script >/dev/null; then cp "$$(command -v rust-script)" $@; else cargo install --locked --root $(TOOLS) rust-script; fi

$(TOOLS)/bin/release-plz:
	mkdir -p $(TOOLS)/bin
	if command -v release-plz >/dev/null && release-plz --version | grep -q ' $(RELEASE_PLZ)$$'; then cp "$$(command -v release-plz)" $@; else cargo install --locked --root $(TOOLS) release-plz --version $(RELEASE_PLZ); fi

# e2fsprogs 1.47.2: mke2fs -d takes a tar (the runner's 1.47.0 refuses it). Hash copied from kernel.org
# sha256sums.asc (signature not verified).
$(TOOLS)/bin/mke2fs: $(TOOLS)/src/e2fsprogs-$(E2FSPROGS).tar.xz
	rm -rf $(TOOLS)/build-e2fs
	mkdir -p $(TOOLS)/build-e2fs $(TOOLS)/bin
	tar xf $< -C $(TOOLS)/build-e2fs
	cd $(TOOLS)/build-e2fs/e2fsprogs-$(E2FSPROGS) && ./configure --prefix=$(TOOLS)/e2fs --without-udev-rules-dir --without-crond-dir --without-systemd-unit-dir --disable-fsck --disable-e2initrd-helper -q && make -j"$$(nproc)" -s && make -s install
	ln -sf $(TOOLS)/e2fs/sbin/* $(TOOLS)/e2fs/bin/* $(TOOLS)/bin/
	rm -rf $(TOOLS)/build-e2fs

# The source, from the first of E2FSPROGS_URLS that gives the pinned file: a source that does not answer, or gives
# other bytes, is named and passed over; with none left nothing is kept. Three runs failed on 2026-12-20 while the
# one source named then, mirrors.edge.kernel.org, did not answer (proof: lpoco/tests/e2fsprogs_sources.rs).
$(TOOLS)/src/e2fsprogs-$(E2FSPROGS).tar.xz:
	mkdir -p $(@D)
	for url in $(E2FSPROGS_URLS); do \
		if curl --fail --silent --show-error --location --connect-timeout 20 --retry 2 --max-time 300 -o $@.part "$$url" \
			&& echo '$(E2FSPROGS_SHA256)  $@.part' | sha256sum -c - >/dev/null; then mv $@.part $@; exit 0; fi; \
		echo "e2fsprogs: $$url did not give the pinned file, the next source is tried" >&2; \
	done; \
	rm -f $@.part; echo "e2fsprogs: no source gave the pinned e2fsprogs-$(E2FSPROGS).tar.xz ($(E2FSPROGS_SHA256))" >&2; exit 1

# nfpm, the lab's version; its tarball's sha256 from the release's checksums.txt.
$(TOOLS)/bin/nfpm:
	rm -rf $(TOOLS)/download-nfpm
	mkdir -p $(TOOLS)/download-nfpm $(TOOLS)/bin
	curl --fail --silent --show-error --location --retry 3 --max-time 180 -o $(TOOLS)/download-nfpm/nfpm.tar.gz https://github.com/goreleaser/nfpm/releases/download/v$(NFPM)/nfpm_$(NFPM)_Linux_x86_64.tar.gz
	echo '$(NFPM_SHA256)  $(TOOLS)/download-nfpm/nfpm.tar.gz' | sha256sum -c -
	tar xzf $(TOOLS)/download-nfpm/nfpm.tar.gz -C $(TOOLS)/download-nfpm nfpm
	install $(TOOLS)/download-nfpm/nfpm $@
	rm -rf $(TOOLS)/download-nfpm
