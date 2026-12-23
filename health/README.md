# health - The phone's health, measured on the phone: one suite that runs scheduled tests, gathers their results, and switches tests on or off with a reason

A Rust crate of the lpoco family; how to use it is in the repository README, its changes in CHANGELOG.md.

## The arm64 .debs on a release

For a phone's Debian (trixie) root, an `lpoco-health-vX.Y.Z` release carries these (releases made before the assets
workflow attached them have none):

| asset | what |
|---|---|
| `lpoco-health_X.Y.Z_arm64.deb` | lpoco-health, its generic checks and its systemd units (`packaging/deb/lpoco-health.nfpm.yaml`) |
| `lpoco-console-scale_X.Y.Z_arm64.deb` | the console-scale step and its unit; depends on `kbd` (`packaging/deb/lpoco-console-scale.nfpm.yaml`) |

Each has its sum beside it as `NAME.deb.sha256`. The run that attaches them packed them and installed them in an arm64
trixie, by the `osfact-deb-arm64` part of `make land-check` that CI runs. Both are ours, 0BSD. neard, which that run
also packs, is not attached: it is upstream's, GPL-2.0-only, and its binary is passed on only with its source beside it
(GPL-2.0 section 3), which the release does not carry.

Fetch them into the folder `device.toml` will name, and check them:

```sh
mkdir -p packages && cd packages
gh release download lpoco-health-vX.Y.Z --repo linux-phone-oco/lab-tools --pattern '*_arm64.deb*'
sha256sum -c *_arm64.deb.sha256
```

Then `device.toml` says which file each package is (osfact's README, "A package that is only a file of the lab"); a
part has to name the package, as `health/suite` and `console/readable` do:

```toml
[package_files]
dir = "packages"                  # relative to device.toml's folder; a link kept out of git

[package_files.debian.lpoco-health]
file = "lpoco-health_X.Y.Z_arm64.deb"
sha256 = "..."                    # the first word of the file's .deb.sha256
may_be_passed_on = true           # ours, 0BSD

[package_files.debian.lpoco-console-scale]
file = "lpoco-console-scale_X.Y.Z_arm64.deb"
sha256 = "..."
may_be_passed_on = true
```
