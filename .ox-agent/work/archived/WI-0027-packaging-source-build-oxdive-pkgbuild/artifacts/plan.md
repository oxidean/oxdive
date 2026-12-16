# WI-0027 plan

S1. `packaging/PKGBUILD.src.template` + `gen-pkgbuild-src.sh` —
    render to a temp dir, grep-assert fields (local smoke run).
S2. release.yml: download tag tarball → sha → render dist/aur-src →
    asset glob + `oxdive.git` AUR push block (mirrors -bin step).
S3. ci.yml pkg-smoke: render src PKGBUILD too, grep fields.
S4. bash -n + smoke run + commit.
