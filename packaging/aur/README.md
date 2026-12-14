# AUR packaging

These two directories are ready to publish as the AUR packages
`v-autoclicker` (builds from the source tag) and `v-autoclicker-bin`
(downloads the published Linux binary). Both currently target `v0.15.0`.

Publishing needs an SSH key registered on the AUR account:

```bash
ssh -T aur@aur.archlinux.org
git clone ssh://aur@aur.archlinux.org/v-autoclicker.git
git clone ssh://aur@aur.archlinux.org/v-autoclicker-bin.git
```

Copy the contents of each directory here into its AUR repository, then commit
and push. Regenerate `.SRCINFO` in each directory after any PKGBUILD edit:

```bash
makepkg --printsrcinfo > .SRCINFO
```

Before pushing to the AUR, validate both recipes with `makepkg --syncdeps
--cleanbuild` (or `namcap`). The source recipe builds with
`V_AUTOCLICKER_DISTRO=1`, and future releases also switch the in-app updater off
for `/usr/` installs. The `v0.15.0` tag predates that guard, so tell users to
update packaged installs through their AUR helper.
