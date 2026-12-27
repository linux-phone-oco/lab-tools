# A reproducible development shell, without flakes: nix-shell. nixpkgs pinned by commit and hash (nixpkgs.nix),
# as in creation-guidelines/lab-agent. It holds what the tests call, not only the compiler, so that the tests pass
# in this shell alone, on any machine (lab-machine's `offload` runs a tree's jobs in its shell.nix):
# rust-script (lpoco-attended's tests), mke2fs and debugfs (image tests), shellcheck, ssh-keygen, script (a pty),
# pgrep, curl, systemctl, and release-plz at the version CI installs (ci.yml). And what the virtual-machine tests
# boot: QEMU for this host, a kernel with its modules and a static busybox, named to the tests by VM_KERNEL,
# VM_MODULES and BUSYBOX_X86_64 (a host of this shell need not keep a kernel under /usr/lib/modules), with cpio,
# modprobe, ldd and the image tests' tools.
let
  pkgs = import ./nixpkgs.nix;
  # release-plz as CI pins it (ci.yml: release-plz@0.4.3); the pin's nixpkgs has 0.3.158. The project's own
  # static build, held by its hash.
  release-plz = pkgs.stdenvNoCC.mkDerivation {
    pname = "release-plz";
    version = "0.4.3";
    src = pkgs.fetchurl {
      url = "https://github.com/release-plz/release-plz/releases/download/release-plz-v0.4.3/release-plz-x86_64-unknown-linux-musl.tar.gz";
      sha256 = "10bn52nxx3glm01wnckada0ja9yajmm5kahdnh1fxfiaxa9glk2a";
    };
    sourceRoot = ".";
    installPhase = "install -D -m 755 release-plz $out/bin/release-plz";
  };
in
pkgs.mkShell {
  packages = with pkgs; [
    cargo rustc clippy rustfmt
    rust-script release-plz
    e2fsprogs shellcheck openssh util-linux procps curl systemd git
    qemu_kvm kmod cpio zstd lz4 dosfstools mtools f2fs-tools glibc.bin
  ];

  VM_KERNEL = "${pkgs.linux}/bzImage";
  VM_MODULES = "${pkgs.linux.modules}/lib/modules/${pkgs.linux.modDirVersion}";
  # the busybox the lab builds the phone's from (google-walleye-lab build/build-busybox.sh, the same tarball by its
  # sha256), not nixpkgs' 1.37: that one's shell has no `sleep` of its own, which the generated init needs once a
  # hand-over has emptied the ramdisk (bringup/README.md, "After a hand-over")
  BUSYBOX_X86_64 = "${pkgs.pkgsStatic.busybox.overrideAttrs (_: {
    version = "1.36.1";
    src = pkgs.fetchurl {
      url = "https://busybox.net/downloads/busybox-1.36.1.tar.bz2";
      sha256 = "b8cc24c9574d809e7279c3be349795c5d5ceb6fdf19ca709f80cde50e47de314";
    };
    patches = [ ];
  })}/bin/busybox";
}
