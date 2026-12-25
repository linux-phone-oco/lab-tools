# A reproducible development shell, without flakes: nix-shell. nixpkgs pinned by commit and hash (nixpkgs.nix),
# as in creation-guidelines/lab-agent. It holds what the tests call, not only the compiler, so that the tests pass
# in this shell alone, on any machine (lab-machine's `offload` runs a tree's jobs in its shell.nix):
# rust-script (lpoco-attended's tests), mke2fs and debugfs (image tests), shellcheck, ssh-keygen, script (a pty),
# pgrep, curl, systemctl, and release-plz at the version CI installs (ci.yml).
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
  ];
}
