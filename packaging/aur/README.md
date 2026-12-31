# AUR packaging

Two AUR recipes are included:

| Package | Source | Version |
|---|---|---|
| `v-autoclicker-git` | Builds `main` from source | `<cargo version>.r<commits>.g<short hash>` |
| `v-autoclicker-bin` | Downloads the latest stable Linux release binary | Currently targets `v0.17.0` |

Both provide `v-autoclicker` and conflict with each other, so install only one:

```bash
yay -S v-autoclicker-git    # or: yay -S v-autoclicker-bin
```

## Publishing

Use an SSH key registered on your AUR account:

```bash
ssh -T aur@aur.archlinux.org
git clone ssh://aur@aur.archlinux.org/v-autoclicker-git.git
git clone ssh://aur@aur.archlinux.org/v-autoclicker-bin.git
```

Copy the contents of each directory here into its AUR repository, then commit
and push. Regenerate `.SRCINFO` after any `PKGBUILD` edit:

```bash
makepkg --printsrcinfo > .SRCINFO
```

Before pushing, validate both recipes with `makepkg --syncdeps --cleanbuild`
(or `namcap`). The source recipe builds with `V_AUTOCLICKER_DISTRO=1`, and the
in-app updater stays off for `/usr/` installs. `v0.15.0` predates that guard;
`v0.15.1` and later include it, so update those packages through the AUR
helper.
